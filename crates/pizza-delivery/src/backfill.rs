//! `pizza-delivery backfill-usage`: reads the saved raw output of past runs
//! again and records corrected usage as new events. The rules are in
//! [`pizza_delivery_core::backfill`].

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use pizza_delivery_core::agents::AdapterKind;
use pizza_delivery_core::api::{Request, Response};
use pizza_delivery_core::backfill::{correction, effective, saved_runs};
use pizza_delivery_core::event::{Actor, EventPayload};
use pizza_delivery_core::routing::RoutingConfig;
use pizza_delivery_core::store::{NewEvent, Store};
use sha2::{Digest, Sha256};

use crate::client::{send_to_running, ClientError};
use crate::config::Config;
use crate::sqlite_store::SqliteStore;

/// Printed after a backfill and in the command's help.
pub const UPGRADE_NOTE: &str = "A corrected ledger cannot be read by a daemon older than this \
version: upgrade and restart the daemon first. Going back to an older version afterwards needs a \
copy of the ledger made before the backfill.";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub corrected: u32,
    /// Already right.
    pub unchanged: u32,
    /// Why each run that could not be read again keeps its recorded usage.
    pub not_correctable: Vec<String>,
}

fn adapter_of(routing: &RoutingConfig, agent: &str) -> Option<AdapterKind> {
    routing.agents.get(agent).map(|a| a.adapter).or_else(|| {
        AdapterKind::ALL
            .iter()
            .copied()
            .find(|k| k.definition().name == agent)
    })
}

pub fn backfill(
    store: &mut dyn Store,
    data_dir: &Path,
    routing: &RoutingConfig,
    now_ms: i64,
    new_id: &dyn Fn() -> String,
) -> Result<BTreeMap<String, Tally>> {
    let mut tallies: BTreeMap<String, Tally> = BTreeMap::new();
    for job in store.list_jobs()? {
        let events = store.read_timeline(&job.id)?;
        let current = effective(&events);
        for run in saved_runs(&events) {
            let tally = tallies.entry(run.agent.clone()).or_default();
            let read = match std::fs::read(data_dir.join(run.raw_path)) {
                Err(_) => Err("is missing"),
                Ok(bytes) if format!("{:x}", Sha256::digest(&bytes)) != run.raw_sha256 => {
                    Err("was overwritten")
                }
                Ok(bytes) => adapter_of(routing, &run.agent)
                    .map(|kind| (kind, String::from_utf8_lossy(&bytes).into_owned()))
                    .ok_or("is from an agent the routing file does not declare"),
            };
            let (kind, stdout) = match read {
                Ok(read) => read,
                Err(why) => {
                    tally.not_correctable.push(format!(
                        "job {} {}: saved output {} {why}",
                        job.id.as_str(),
                        run.agent,
                        run.raw_path
                    ));
                    continue;
                }
            };
            let recorded = current.iter().find_map(|e| match &e.payload {
                EventPayload::AgentFinished { usage } if e.id == run.finished.id => Some(usage),
                _ => None,
            });
            let Some(payload) = recorded.and_then(|r| correction(&run, r, kind, &stdout)) else {
                if recorded.is_some_and(|r| r.total_tokens().is_some() || r.cost_microusd.is_some())
                {
                    tally.unchanged += 1;
                } else {
                    tally.not_correctable.push(format!(
                        "job {} {}: saved output {} contains no usable counts",
                        job.id.as_str(),
                        run.agent,
                        run.raw_path
                    ));
                }
                continue;
            };
            store.append_event(NewEvent {
                id: new_id(),
                job_id: job.id.clone(),
                stage_id: run.finished.stage_id.clone(),
                ts_ms: now_ms,
                actor: Actor::Daemon,
                payload,
            })?;
            tally.corrected += 1;
        }
    }
    Ok(tallies)
}

/// A daemon from before this version stops reading a job once it is corrected,
/// so nothing is written while one is running on this ledger.
fn check_daemon(reply: Result<Response, ClientError>) -> Result<()> {
    match reply {
        Ok(Response::Version { .. }) | Err(ClientError::Unreachable(_)) => Ok(()),
        _ => bail!(
            "the daemon did not confirm it can read a corrected ledger; upgrade and restart it, \
             then run the backfill again"
        ),
    }
}

pub fn run(config: &Config, ledger: &Path, data_dir: &Path) -> Result<()> {
    let same = |a: &Path, b: &Path| matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b);
    if same(ledger, &config.db_path()) {
        check_daemon(send_to_running(
            config,
            &Request::Version,
            Duration::from_secs(2),
        ))?;
    }
    let mut store = SqliteStore::open(ledger)
        .with_context(|| format!("opening the ledger {}", ledger.display()))?;
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_millis();
    let tallies = backfill(
        &mut store,
        data_dir,
        &config.routing,
        i64::try_from(now_ms)?,
        &|| ulid::Ulid::new().to_string(),
    )?;
    println!(
        "{:<12} {:>9} {:>9} {:>10}",
        "AGENT", "corrected", "unchanged", "unreadable"
    );
    for (agent, t) in &tallies {
        println!(
            "{agent:<12} {:>9} {:>9} {:>10}",
            t.corrected,
            t.unchanged,
            t.not_correctable.len()
        );
    }
    let kept: Vec<&String> = tallies.values().flat_map(|t| &t.not_correctable).collect();
    if !kept.is_empty() {
        println!("\nNot correctable, these runs keep their recorded usage:");
        for line in kept {
            println!("  {line}");
        }
    }
    println!("\n{UPGRADE_NOTE}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pizza_delivery_core::id::JobId;
    use pizza_delivery_core::store::NewJob;
    use pizza_delivery_core::{JobState, Priority};

    const RAW: &str =
        "{\"type\":\"result\",\"modelUsage\":{\"m\":{\"inputTokens\":4,\"outputTokens\":6}}}\n";

    #[test]
    fn nothing_is_written_under_a_daemon_too_old_to_say_its_version() {
        let old_daemon = Response::Error {
            error: pizza_delivery_core::api::ApiError {
                kind: pizza_delivery_core::api::ErrorKind::Usage,
                message: "bad request: unknown variant `version`".to_owned(),
                matches: vec![],
            },
        };
        assert!(check_daemon(Ok(old_daemon)).is_err());
        let version = "1".to_owned();
        assert!(check_daemon(Ok(Response::Version { version })).is_ok());
        assert!(check_daemon(Err(ClientError::Unreachable("s".to_owned()))).is_ok());
    }

    #[test]
    fn a_finished_job_is_corrected_once_from_its_saved_output() -> Result<()> {
        let dir = tempfile::TempDir::new()?;
        std::fs::write(dir.path().join("raw"), RAW)?;
        let config = Config::from_lookup(|key| {
            (key == "PIZZA_DELIVERY_DATA_DIR").then(|| dir.path().to_string_lossy().into_owned())
        })?;
        let ledger = config.db_path();
        let mut store = SqliteStore::open(&ledger)?;
        let job = JobId::new("J1");
        store.enqueue_job(NewJob {
            id: job.clone(),
            event_id: "E0".to_owned(),
            prompt: "p".to_owned(),
            repo: None,
            priority: Priority::Normal,
            follow_up: None,
            options: None,
            submitted_at_ms: 0,
        })?;
        let payloads = [
            EventPayload::AgentInvoked {
                agent: "claude".to_owned(),
                template: "implement".to_owned(),
                version: 1,
                prompt_sha256: String::new(),
            },
            EventPayload::ArtifactRecorded {
                kind: "raw-output".to_owned(),
                path: "raw".to_owned(),
                sha256: format!("{:x}", Sha256::digest(RAW)),
            },
            EventPayload::AgentFinished {
                usage: Default::default(),
            },
        ];
        for (n, payload) in payloads.into_iter().enumerate() {
            store.append_event(NewEvent {
                id: format!("E{}", n + 1),
                job_id: job.clone(),
                stage_id: Some("S1".to_owned()),
                ts_ms: 0,
                actor: Actor::Daemon,
                payload,
            })?;
        }
        store.append_event(NewEvent {
            id: "E9".to_owned(),
            job_id: job.clone(),
            stage_id: None,
            ts_ms: 0,
            actor: Actor::Daemon,
            payload: EventPayload::JobCompleted {},
        })?;
        let original = store.read_timeline(&job)?;
        let listener = std::os::unix::net::UnixListener::bind(&config.socket_path)?;
        let daemon = std::thread::spawn(move || -> Result<()> {
            use std::io::{BufRead, BufReader, Write};

            let (mut socket, _) = listener.accept()?;
            let mut request = String::new();
            BufReader::new(&socket).read_line(&mut request)?;
            assert!(matches!(serde_json::from_str(&request)?, Request::Version));
            writeln!(socket, "null")?;
            Ok(())
        });
        let Err(refused) = run(&config, &ledger, dir.path()) else {
            bail!("old daemon must prevent backfill");
        };
        daemon
            .join()
            .map_err(|_| anyhow::anyhow!("mock daemon panicked"))??;
        assert!(refused.to_string().contains("upgrade and restart"));
        assert_eq!(store.read_timeline(&job)?, original);

        let routing = RoutingConfig::builtin("claude");
        let mut run = || backfill(&mut store, dir.path(), &routing, 1, &|| "F1".to_owned());

        assert_eq!(run()?["claude"].corrected, 1);
        assert_eq!(run()?["claude"].unchanged, 1);
        assert_eq!(store.list_jobs()?[0].state, JobState::Completed);

        std::fs::write(dir.path().join("raw"), "a later run")?;
        let tallies = backfill(&mut store, dir.path(), &routing, 1, &|| "F2".to_owned())?;
        assert_eq!(
            tallies["claude"].not_correctable,
            ["job J1 claude: saved output raw was overwritten"]
        );
        Ok(())
    }
}
