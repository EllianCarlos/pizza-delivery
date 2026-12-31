//! Cancelling a job, through the real binary with a fake agent and `gh`.

mod harness;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

use harness::{Harness, TestResult, VALID_HANDOFF_AGENT};

fn wait_until(what: &str, secs: u64, mut ready: impl FnMut() -> TestResult<bool>) -> TestResult {
    let deadline = Instant::now() + Duration::from_secs(secs);
    loop {
        if ready()? {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!("timed out waiting for {what}").into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Whether the process still runs; a zombie has already ended.
fn alive(pid: &str) -> bool {
    fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|stat| {
            stat.rsplit_once(')')
                .map(|(_, rest)| !rest.starts_with(" Z"))
        })
        .unwrap_or(false)
}

fn leases(h: &Harness) -> TestResult<i64> {
    Ok(h.raw_db()?
        .query_row("SELECT COUNT(*) FROM leases", [], |r| r.get(0))?)
}

fn cancel(h: &Harness, id: &str) -> TestResult<String> {
    let out = h.run(&["cancel", id])?;
    assert_eq!(out.code, 0, "{}", out.stderr);
    Ok(out.stdout)
}

fn agent_and_child_are_gone_after_cancel(traps: &str) -> TestResult {
    let pids = tempfile::TempDir::new()?;
    let dir = pids.path().display().to_string();
    let script = format!(
        "#!/bin/sh\n{traps}\nsleep 120 &\necho $! > {dir}/child\necho $$ > {dir}/agent.tmp\nmv {dir}/agent.tmp {dir}/agent\nwait\n"
    );
    let h = Harness::with_agent(&script)?;
    let id = h.submit_in_repo("long job")?;
    wait_until("the agent to start", 15, || {
        Ok(pids.path().join("agent").exists())
    })?;
    let read = |name: &str| -> TestResult<String> {
        Ok(fs::read_to_string(pids.path().join(name))?
            .trim()
            .to_owned())
    };
    let (agent, child) = (read("agent")?, read("child")?);

    cancel(&h, &id)?;

    wait_until("the agent and its child to die", 4, || {
        Ok(!alive(&agent) && !alive(&child))
    })?;
    wait_until("the lease to go", 5, || Ok(leases(&h)? == 0))?;
    Ok(())
}

#[test]
fn cancelling_stops_the_agent_and_the_processes_it_started() -> TestResult {
    agent_and_child_are_gone_after_cancel("")
}

#[test]
fn cancelling_stops_an_agent_that_ignores_the_polite_signal() -> TestResult {
    agent_and_child_are_gone_after_cancel("trap '' TERM")
}

/// A `gh` whose PR checks stay pending until `green` exists; every call is
/// logged.
fn gh_with_pending_checks(dir: &Path) -> TestResult<String> {
    let at = dir.display();
    let script = format!(
        r#"#!/bin/sh
echo "$1 $2" >> {at}/gh.log
case "$1 $2" in
"pr create") echo https://github.com/o/r/pull/1;;
"pr view")
  if [ -e {at}/green ]; then state=COMPLETED; else state=IN_PROGRESS; fi
  echo '{{"mergeable":"MERGEABLE","mergeStateStatus":"CLEAN","statusCheckRollup":[{{"name":"ci","status":"'$state'","conclusion":"SUCCESS"}}]}}';;
esac
"#
    );
    fs::write(dir.join("gh"), script)?;
    fs::set_permissions(dir.join("gh"), fs::Permissions::from_mode(0o755))?;
    Ok(format!("{at}:{}", std::env::var("PATH")?))
}

#[test]
fn cancelling_during_the_ci_wait_ends_the_wait() -> TestResult {
    let gh = tempfile::TempDir::new()?;
    let agent = VALID_HANDOFF_AGENT.replacen("#!/bin/sh\n", "#!/bin/sh\necho work > work.txt\n", 1);
    let h = Harness::with_agent(&agent)?.with_env("PATH", &gh_with_pending_checks(gh.path())?);
    let id = h.submit_in_repo("change something")?;
    let log = || fs::read_to_string(gh.path().join("gh.log")).unwrap_or_default();
    wait_until("the CI wait to start", 30, || Ok(log().contains("pr view")))?;

    let shown = cancel(&h, &id)?;

    wait_until("the wait to end", 5, || Ok(leases(&h)? == 0))?;
    fs::write(gh.path().join("green"), "")?;
    std::thread::sleep(Duration::from_millis(500));
    assert!(!log().contains("pr ready"), "{}", log());
    assert!(!log().contains("pr merge"), "{}", log());
    assert_eq!(h.wait_for_end(&id)?["state"], "cancelled");
    assert!(
        shown.contains("https://github.com/o/r/pull/1"),
        "the owner is not told about the open PR: {shown}"
    );
    assert!(h.run(&["inbox"])?.stdout.contains("stays open"));
    let again = h.run(&["cancel", &id])?;
    assert_eq!(again.code, 2);
    assert!(
        again.stderr.contains("already cancelled"),
        "{}",
        again.stderr
    );
    Ok(())
}

#[test]
fn cancelling_interrupts_the_running_ci_command_and_releases_the_lease() -> TestResult {
    let gh = tempfile::TempDir::new()?;
    let at = gh.path().display();
    let script = format!(
        r#"#!/bin/sh
case "$1 $2" in
"pr create") echo https://github.com/o/r/pull/1;;
"pr view")
  trap '' TERM
  sleep 120 &
  echo "$$ $!" > {at}/pids.tmp
  mv {at}/pids.tmp {at}/pids
  wait;;
"pr ready"|"pr merge") touch {at}/merged;;
esac
"#
    );
    fs::write(gh.path().join("gh"), script)?;
    fs::set_permissions(gh.path().join("gh"), fs::Permissions::from_mode(0o755))?;
    let path = format!("{at}:{}", std::env::var("PATH")?);
    let agent = VALID_HANDOFF_AGENT.replacen("#!/bin/sh\n", "#!/bin/sh\necho work > work.txt\n", 1);
    let h = Harness::with_agent(&agent)?.with_env("PATH", &path);
    let id = h.submit_in_repo("change something")?;
    let pids = gh.path().join("pids");
    wait_until("the CI command to start", 30, || Ok(pids.exists()))?;
    let pids = fs::read_to_string(pids)?;

    let (status, reply) = h.http("POST", &format!("/api/jobs/{id}/cancel"), None)?;

    assert_eq!(status, 200, "{reply}");
    assert!(reply.to_string().contains("https://github.com/o/r/pull/1"));
    wait_until("the CI command and its child to stop", 4, || {
        Ok(pids.split_whitespace().all(|pid| !alive(pid)))
    })?;
    wait_until("the lease to go", 5, || Ok(leases(&h)? == 0))?;
    assert_eq!(h.wait_for_end(&id)?["state"], "cancelled");
    assert!(!gh.path().join("merged").exists());
    Ok(())
}

#[test]
fn cancelling_during_push_preflight_leaves_the_remote_branch_untouched() -> TestResult {
    let bin = tempfile::TempDir::new()?;
    let at = bin.path().display();
    let real_path = std::env::var("PATH")?;
    let git = format!(
        r#"#!/bin/sh
case "$3 $4" in
"log --name-only")
  touch {at}/checking
  for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do
    [ -e {at}/release ] && break
    sleep 0.5
  done;;
"push --set-upstream")
  touch {at}/pushed;;
esac
PATH='{real_path}' exec git "$@"
"#
    );
    fs::write(bin.path().join("git"), git)?;
    fs::set_permissions(bin.path().join("git"), fs::Permissions::from_mode(0o755))?;
    let agent = VALID_HANDOFF_AGENT.replacen("#!/bin/sh\n", "#!/bin/sh\necho work > work.txt\n", 1);
    let h = Harness::with_agent(&agent)?.with_env("PATH", &gh_with_pending_checks(bin.path())?);
    let id = h.submit_in_repo("change something")?;
    wait_until("push preflight to start", 30, || {
        Ok(bin.path().join("checking").exists())
    })?;

    cancel(&h, &id)?;
    fs::write(bin.path().join("release"), "")?;

    wait_until("the lease to go", 5, || Ok(leases(&h)? == 0))?;
    assert!(!bin.path().join("pushed").exists());
    assert!(!bin.path().join("gh.log").exists());
    assert_eq!(h.wait_for_end(&id)?["state"], "cancelled");
    Ok(())
}

#[test]
fn a_queued_job_is_cancelled_over_http_and_stays_so_across_a_restart() -> TestResult {
    let h = Harness::with_agent("#!/bin/sh\nsleep 120\n")?
        .with_env("PIZZA_DELIVERY_MAX_RUNNING", "1")
        .with_env("PIZZA_DELIVERY_SHUTDOWN_GRACE_MS", "100");
    let repo = h.repo()?.display().to_string();
    let submit = |prompt: &str| -> TestResult<String> {
        let out = h.run(&["--repo", &repo, prompt])?;
        let line = out.json_lines()?;
        let id = line.first().and_then(|v| v["id"].as_str());
        Ok(id.ok_or("no id")?.to_owned())
    };
    let running = submit("first")?;
    let queued = submit("second")?;

    let (status, reply) = h.http("POST", &format!("/api/jobs/{queued}/cancel"), None)?;
    assert_eq!(status, 200, "{reply}");
    cancel(&h, &running)?;
    wait_until("the lease to go", 5, || Ok(leases(&h)? == 0))?;
    assert_eq!(h.run(&["stop"])?.code, 0);

    wait_until("the next daemon to answer", 15, || {
        Ok(h.run(&["status", &queued])?.code == 0)
    })?;
    for id in [&running, &queued] {
        assert_eq!(h.wait_for_end(id)?["state"], "cancelled");
    }
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(leases(&h)?, 0);
    Ok(())
}
