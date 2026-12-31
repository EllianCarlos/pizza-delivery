use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use listenfd::ListenFd;
use pizza_delivery_core::api::{ApiError, ErrorKind};
use pizza_delivery_core::{ExpiredLease, JobId, Request, Response, Store, TriageOptions};

use crate::agent::{CliAgent, Fleet};
use crate::config::Config;
use crate::git::{Git, LockedGit, SystemGit};
use crate::handler::{handle, Env, SystemEnv};
use crate::http;
use crate::lock::acquire;
use crate::notify::{MakoNotifier, NotifyingStore};
use crate::process::stop_leased_group;
use crate::push::{FanOut, Push, Subscriptions, Vapid, WebPushNotifier};
use crate::remote::Gate;
use crate::sandbox::{ensure_compatible, load_trust, SystemProbe};
use crate::sqlite_store::SqliteStore;
use crate::storage::{free_bytes, health, Health};
use crate::triage::{
    analyze, AgentTieBreaker, ContextSource, ConventionsSource, Deps, EngramSource, LedgerSource,
    MnemonSource, SystemIndex, Triager,
};
use crate::worker::{McpSetup, MemorySetup, SpaceGuard, Worker, WorkerConfig};
use pizza_delivery_core::notify::{parse_muted, Dispatcher, Notifier};
use pizza_delivery_core::routing::AdapterKind;

pub enum Bound {
    Listener(UnixListener),
    AlreadyRunning,
}

pub fn bind(config: &Config) -> Result<Bound> {
    let mut fds = ListenFd::from_env();
    if let Some(listener) = fds.take_unix_listener(0).context("inherited socket")? {
        return Ok(Bound::Listener(listener));
    }
    if let Some(parent) = config.socket_path.parent() {
        std::fs::create_dir_all(parent).context("create socket directory")?;
    }
    if config.socket_path.exists() {
        if UnixStream::connect(&config.socket_path).is_ok() {
            return Ok(Bound::AlreadyRunning);
        }
        std::fs::remove_file(&config.socket_path).context("remove stale socket")?;
    }
    match UnixListener::bind(&config.socket_path) {
        Ok(listener) => Ok(Bound::Listener(listener)),
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => Ok(Bound::AlreadyRunning),
        Err(e) => Err(e).context("bind socket"),
    }
}

pub fn run(config: &Config) -> Result<()> {
    let listener = match bind(config)? {
        Bound::Listener(l) => l,
        Bound::AlreadyRunning => return Ok(()),
    };
    let _data = crate::storage::lock_for_use(&config.data_dir)?;
    crate::storage::check(&config.locations)?;
    let trust = load_trust(&config.trust_path)?;
    ensure_compatible(
        &trust,
        &config.agent_command.to_string_lossy(),
        &SystemProbe,
    )?;
    let store: Box<dyn Store> = Box::new(SqliteStore::open(&config.db_path())?);
    let env = DaemonEnv {
        index: SystemIndex {
            projects_dir: config.projects_dir.clone(),
            engram_db: config.engram_db.clone(),
        },
    };
    serve(listener, store, Arc::new(env), config)
}

/// The daemon's environment: the system clock and ids, plus a repository
/// check at submit time so a mistyped repo is rejected before it queues.
struct DaemonEnv {
    index: SystemIndex,
}

impl Env for DaemonEnv {
    fn now_ms(&self) -> i64 {
        SystemEnv.now_ms()
    }

    fn new_ulid(&self) -> String {
        SystemEnv.new_ulid()
    }

    fn check_repo(&self, repo: &str) -> Result<String, String> {
        use crate::triage::ProjectIndex;
        use pizza_delivery_core::triage::{match_repo, RepoMatch};
        let path = std::path::Path::new(repo.trim());
        if path.is_absolute() {
            return if path.join(".git").exists() {
                Ok(path.canonicalize().map_or_else(
                    |_| repo.trim().to_owned(),
                    |p| p.to_string_lossy().into_owned(),
                ))
            } else {
                Err(format!("repository {repo:?} is not a git checkout"))
            };
        }
        match match_repo(repo, &self.index.projects()) {
            RepoMatch::Found(path) => Ok(path),
            RepoMatch::Unknown { suggestions } if suggestions.is_empty() => Err(format!(
                "repository {repo:?} was not found under {}",
                self.index.projects_dir.display()
            )),
            RepoMatch::Unknown { suggestions } => Err(format!(
                "repository {repo:?} was not found; did you mean {}?",
                suggestions.join(" or ")
            )),
        }
    }
}

fn with_deps<T>(
    store: &Mutex<Box<dyn Store>>,
    config: &Config,
    agent: &CliAgent,
    f: impl FnOnce(Deps<'_>) -> T,
) -> T {
    let index = SystemIndex {
        projects_dir: config.projects_dir.clone(),
        engram_db: config.engram_db.clone(),
    };
    let tie_breaker = AgentTieBreaker {
        agent,
        cwd: config.data_dir.clone(),
        grace: Duration::from_millis(config.kill_grace_ms),
    };
    let engram = EngramSource {
        command: config.engram_command.clone(),
    };
    let mnemon = MnemonSource {
        command: config.mnemon_command.clone(),
    };
    let ledger = LedgerSource { store };
    let sources: Vec<&dyn ContextSource> = vec![&engram, &mnemon, &ledger, &ConventionsSource];
    f(Deps {
        index: &index,
        tie_breaker: &tie_breaker,
        sources,
    })
}

/// The dry-run path shared by the CLI socket and the HTTP API: validate, then
/// triage without enqueuing anything.
pub fn triage_response(
    store: &Mutex<Box<dyn Store>>,
    config: &Config,
    prompt: &str,
    repo: Option<&str>,
    options: Option<TriageOptions>,
) -> Response {
    if prompt.trim().is_empty() {
        return failure(ErrorKind::Usage, "prompt must not be empty");
    }
    if let Some(Err(reason)) = options.as_ref().map(TriageOptions::validate) {
        return failure(ErrorKind::Usage, reason.to_string());
    }
    dry_run(
        store,
        config,
        prompt,
        repo,
        options.filter(|o| !o.is_empty()).as_ref(),
    )
}

fn dry_run(
    store: &Mutex<Box<dyn Store>>,
    config: &Config,
    prompt: &str,
    repo: Option<&str>,
    options: Option<&TriageOptions>,
) -> Response {
    let agent = CliAgent::new(AdapterKind::Claude, &config.agent_command);
    let report = with_deps(store, config, &agent, |deps| {
        analyze(prompt, repo, options, &deps)
    });
    Response::Triaged {
        outcome: report.outcome,
        context_sources: report.context.map(|c| c.included).unwrap_or_default(),
    }
}

fn command_available(command: &std::path::Path) -> bool {
    if command.components().count() > 1 {
        return command.is_file();
    }
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(command).is_file()))
}

fn worker_config(config: &Config) -> Result<WorkerConfig> {
    Ok(WorkerConfig {
        trust: load_trust(&config.trust_path)?,
        data_dir: config.locations.clone(),
        space: Some(SpaceGuard {
            limits: config.space_limits,
            free: crate::storage::free_bytes,
        }),
        holder: format!("daemon-{}", std::process::id()),
        lease_ttl_ms: config.lease_ttl_ms,
        heartbeat_ms: u64::try_from(config.lease_ttl_ms / 3)
            .unwrap_or(1000)
            .max(10),
        timeout: config.stage_timeout_secs.map(Duration::from_secs),
        kill_grace: Duration::from_millis(config.kill_grace_ms),
        caps: config.caps,
        retention_ms: config.retention_ms,
        budget_cap_tokens: config.budget_cap_tokens,
        budget_cap_microusd: config.budget_cap_microusd,
        gate: config.gate,
        budget_defaults: config.budget_defaults,
        require_triage: true,
        auto_merge: config.auto_merge,
        shadow: config.shadow.clone(),
        mcp: config.mcp_catalog.exists().then(|| McpSetup {
            broker: std::env::current_exe().unwrap_or_else(|_| PathBuf::from("pizza-delivery")),
            catalog: config.mcp_catalog.clone(),
            secrets: config.mcp_secrets.clone(),
        }),
        memory: (command_available(&config.engram_command)
            && command_available(&config.mnemon_command))
        .then(|| MemorySetup {
            engram: config.engram_command.clone(),
            mnemon: config.mnemon_command.clone(),
        }),
    })
}

fn work_loop(
    store: &Mutex<Box<dyn Store>>,
    env: &dyn Env,
    git: &dyn Git,
    config: &Config,
    stop: &AtomicBool,
) {
    let fleet = Fleet::from_routing(&config.routing);
    let worker_config = match worker_config(config) {
        Ok(worker_config) => worker_config,
        Err(e) => {
            eprintln!("trust config: {e:#}");
            return;
        }
    };
    let worker = Worker {
        store,
        env,
        git,
        fleet: &fleet,
        routing: &config.routing,
        config: &worker_config,
        claim: None,
    };
    while !stop.load(Ordering::SeqCst) {
        match worker.run_once() {
            Ok(true) => {}
            Ok(false) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => {
                eprintln!("worker: {e:#}");
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    }
}

fn triage_loop(store: &Mutex<Box<dyn Store>>, env: &dyn Env, config: &Config, stop: &AtomicBool) {
    let agent = CliAgent::new(AdapterKind::Claude, &config.agent_command);
    let mut reported = Vec::new();
    while !stop.load(Ordering::SeqCst) {
        // Triage starts a new job, so it waits out a full disk too.
        let health = disk_health(config);
        if health.notices != reported {
            for notice in &health.notices {
                eprintln!("storage: {notice}");
            }
            reported = health.notices;
        }
        if health.blocked {
            std::thread::sleep(Duration::from_millis(500));
            continue;
        }
        let triaged = with_deps(store, config, &agent, |deps| {
            Triager {
                store,
                env,
                data_dir: &config.locations,
                deps,
                agent: agent.name(),
                budget_cap_tokens: config.budget_cap_tokens,
                budget_defaults: config.budget_defaults,
            }
            .tick()
        });
        match triaged {
            Ok(true) => continue,
            Ok(false) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => {
                eprintln!("triage: {e:#}");
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    }
}

const SWEEP_EVERY: Duration = Duration::from_secs(60);

fn janitor_loop(
    store: &Mutex<Box<dyn Store>>,
    env: &dyn Env,
    git: &dyn Git,
    config: &Config,
    stop: &AtomicBool,
) {
    let fleet = Fleet::from_routing(&config.routing);
    let worker_config = match worker_config(config) {
        Ok(worker_config) => worker_config,
        Err(e) => {
            eprintln!("trust config: {e:#}");
            return;
        }
    };
    let worker = Worker {
        store,
        env,
        git,
        fleet: &fleet,
        routing: &config.routing,
        config: &worker_config,
        claim: None,
    };
    let mut last_sweep = Instant::now();
    while !stop.load(Ordering::SeqCst) {
        if let Err(e) = worker.reap() {
            eprintln!("janitor: {e:#}");
        }
        if last_sweep.elapsed() >= SWEEP_EVERY {
            last_sweep = Instant::now();
            if let Err(e) = worker.sweep() {
                eprintln!("janitor: {e:#}");
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn join_within(handles: Vec<JoinHandle<()>>, grace: Duration) {
    let deadline = Instant::now() + grace;
    while Instant::now() < deadline && handles.iter().any(|h| !h.is_finished()) {
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub fn serve(
    listener: UnixListener,
    store: Box<dyn Store>,
    env: Arc<dyn Env>,
    config: &Config,
) -> Result<()> {
    listener
        .set_nonblocking(true)
        .context("nonblocking listener")?;
    let push = Arc::new(Push {
        vapid: Vapid::load_or_create(&config.data_dir.join("vapid.pk8"))
            .map_err(|e| anyhow::anyhow!("vapid keys: {e}"))?,
        subscriptions: Subscriptions::open(config.data_dir.join("push-subscriptions.json")),
        subject: config.vapid_subject.clone(),
    });
    let mut notifiers: Vec<Box<dyn Notifier>> =
        vec![Box::new(WebPushNotifier::new(Arc::clone(&push)))];
    if let Some(command) = &config.notify_command {
        notifiers.push(Box::new(MakoNotifier::new(
            command.clone(),
            config.notify_opener.clone(),
        )));
    }
    let store: Box<dyn Store> = Box::new(NotifyingStore::new(
        store,
        Dispatcher::new(
            Box::new(FanOut(notifiers)),
            parse_muted(&config.notify_muted),
            config.web_url.clone(),
        ),
    ));
    let store = Arc::new(Mutex::new(store));
    let stop = Arc::new(AtomicBool::new(false));
    let git = Arc::new(LockedGit::new(SystemGit));
    let mut handles: Vec<JoinHandle<()>> = Vec::new();
    {
        let fleet = Fleet::from_routing(&config.routing);
        let worker_config = worker_config(config)?;
        let recovery = Worker {
            store: store.as_ref(),
            env: env.as_ref(),
            git: git.as_ref(),
            fleet: &fleet,
            routing: &config.routing,
            config: &worker_config,
            claim: None,
        };
        if let Err(e) = recovery.reap() {
            eprintln!("recovery: {e:#}");
        }
    }
    for _ in 0..config.caps.global.max(1) {
        let (store, env, git, stop) = (
            Arc::clone(&store),
            Arc::clone(&env),
            Arc::clone(&git),
            Arc::clone(&stop),
        );
        let config = config.clone();
        handles.push(std::thread::spawn(move || {
            work_loop(&store, env.as_ref(), git.as_ref(), &config, &stop)
        }));
    }
    {
        let (store, env, stop) = (Arc::clone(&store), Arc::clone(&env), Arc::clone(&stop));
        let config = config.clone();
        handles.push(std::thread::spawn(move || {
            triage_loop(&store, env.as_ref(), &config, &stop)
        }));
    }
    {
        let (store, env, git, stop) = (
            Arc::clone(&store),
            Arc::clone(&env),
            Arc::clone(&git),
            Arc::clone(&stop),
        );
        let config = config.clone();
        std::thread::spawn(move || {
            janitor_loop(&store, env.as_ref(), git.as_ref(), &config, &stop)
        });
    }
    let kill_grace = Duration::from_millis(config.kill_grace_ms);
    match TcpListener::bind(("127.0.0.1", config.http_port)) {
        Ok(http_listener) => {
            let api = http::Api {
                store: Arc::clone(&store),
                env: Arc::clone(&env),
                stop: Arc::clone(&stop),
                kill_grace,
                data_dir: config.locations.clone(),
                push: Arc::clone(&push),
                config: Arc::new(config.clone()),
                gate: Arc::new(match &config.remote {
                    Some(remote) => Gate::new(remote, config.reject_window_ms),
                    None => Gate::local_only(config.reject_window_ms),
                }),
            };
            std::thread::spawn(move || http::listen(http_listener, api));
        }
        Err(e) => eprintln!("http api disabled: port {}: {e}", config.http_port),
    }
    while !stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _)) => {
                let store = Arc::clone(&store);
                let env = Arc::clone(&env);
                let stop = Arc::clone(&stop);
                let config = config.clone();
                std::thread::spawn(move || {
                    let _ = connection(stream, &store, env.as_ref(), &stop, &config, kill_grace);
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(e).context("accept"),
        }
    }
    join_within(handles, Duration::from_millis(config.shutdown_grace_ms));
    Ok(())
}

fn stop_running_stage(store: &Mutex<Box<dyn Store>>, job: &JobId, grace: Duration) {
    let lease = store
        .lock()
        .ok()
        .and_then(|guard| guard.lease_of_job(job).ok().flatten());
    if let Some(ExpiredLease {
        pid: Some(pid),
        pid_start: Some(start),
        ..
    }) = lease
    {
        stop_leased_group(pid, start, grace);
    }
}

fn connection(
    stream: UnixStream,
    store: &Mutex<Box<dyn Store>>,
    env: &dyn Env,
    stop: &AtomicBool,
    config: &Config,
    kill_grace: Duration,
) -> Result<()> {
    stream.set_nonblocking(false)?;
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line)?;
    let response = match serde_json::from_str::<Request>(&line) {
        Ok(Request::Triage {
            prompt,
            repo,
            options,
        }) => triage_response(store, config, &prompt, repo.as_deref(), options),
        Ok(request) => with_notices(dispatch(request, store, env, stop, kill_grace), config),
        Err(e) => failure(ErrorKind::Usage, format!("bad request: {e}")),
    };
    let mut out = &stream;
    writeln!(out, "{}", serde_json::to_string(&response)?)?;
    Ok(())
}

/// Adds what is wrong with the daemon itself to a job listing.
pub fn with_notices(mut response: Response, config: &Config) -> Response {
    if let Response::Jobs { notices, .. } = &mut response {
        *notices = disk_health(config).notices;
    }
    response
}

fn disk_health(config: &Config) -> Health {
    health(&config.locations, config.space_limits, free_bytes)
}

pub fn dispatch(
    request: Request,
    store: &Mutex<Box<dyn Store>>,
    env: &dyn Env,
    stop: &AtomicBool,
    kill_grace: Duration,
) -> Response {
    let stopping = request == Request::Stop;
    let response = match acquire(store, "store") {
        Ok(mut guard) => handle(request, guard.as_mut(), env),
        Err(e) => failure(ErrorKind::Internal, e.to_string()),
    };
    if stopping {
        stop.store(true, Ordering::SeqCst);
    }
    if let Response::Cancelled { id, .. } = &response {
        stop_running_stage(store, id, kill_grace);
    }
    response
}

fn failure(kind: ErrorKind, message: impl Into<String>) -> Response {
    Response::Error {
        error: ApiError {
            kind,
            message: message.into(),
            matches: vec![],
        },
    }
}
