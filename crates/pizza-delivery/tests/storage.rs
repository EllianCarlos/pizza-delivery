mod harness;

use std::path::Path;
use std::time::{Duration, Instant};

use harness::{Harness, TestResult};
use tempfile::TempDir;

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// `move` refuses until the stopped daemon has exited, so retry for a while.
fn move_data(h: &Harness, what: &str, to: &Path) -> TestResult {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let cli = h.run(&["move", what, &text(to)])?;
        if cli.code == 0 {
            return Ok(());
        }
        if !cli.stderr.contains("in use") || Instant::now() > deadline {
            return Err(format!("move {what} failed: {}", cli.stderr).into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn artifact_names(h: &Harness, id: &str) -> TestResult<Vec<String>> {
    let job = h.get(&format!("/api/jobs/{id}/detail"))?;
    let count = job["artifacts"].as_array().map_or(0, Vec::len);
    let mut read = Vec::new();
    for n in 0..count {
        let artifact = h.get(&format!("/api/jobs/{id}/artifacts/{n}"))?;
        read.push(
            artifact["path"]
                .as_str()
                .ok_or_else(|| format!("artifact {n} unreadable: {artifact}"))?
                .to_owned(),
        );
    }
    Ok(read)
}

#[test]
fn a_job_runs_with_its_data_on_a_second_location() -> TestResult {
    let disk = TempDir::new()?;
    for dir in ["ledger", "artifacts", "logs", "metrics", "worktrees"] {
        std::fs::create_dir(disk.path().join(dir))?;
    }
    let mut h = Harness::new()?;
    for (key, dir) in [
        ("PIZZA_DELIVERY_LEDGER_DIR", "ledger"),
        ("PIZZA_DELIVERY_ARTIFACTS_DIR", "artifacts"),
        ("PIZZA_DELIVERY_LOGS_DIR", "logs"),
        ("PIZZA_DELIVERY_METRICS_DIR", "metrics"),
        ("PIZZA_DELIVERY_WORKTREES_DIR", "worktrees"),
    ] {
        h = h.with_env(key, &text(&disk.path().join(dir)));
    }

    let id = h.submit_in_repo("do the thing")?;
    assert_eq!(h.wait_for_end(&id)?["state"], "completed");

    assert!(disk.path().join("ledger/ledger.sqlite3").is_file());
    assert!(disk.path().join("artifacts").join(&id).is_dir());
    assert!(disk.path().join("worktrees/my-repo").join(&id).is_dir());
    assert!(!h.db_path().exists());
    assert!(!h.data_dir().join("jobs").exists());
    assert!(!h.data_dir().join("worktrees").exists());
    let paths = artifact_names(&h, &id)?;
    assert!(paths.iter().any(|p| p.starts_with("jobs/")), "{paths:?}");
    Ok(())
}

#[test]
fn moved_data_still_resolves_and_worktrees_stay_valid() -> TestResult {
    let disk = TempDir::new()?;
    let h = Harness::new()?;
    let id = h.submit_in_repo("do the thing")?;
    assert_eq!(h.wait_for_end(&id)?["state"], "completed");
    let before = artifact_names(&h, &id)?;
    h.run(&["stop"])?;

    let ledger = disk.path().join("ledger");
    let artifacts = disk.path().join("artifacts");
    let worktrees = disk.path().join("worktrees");
    move_data(&h, "artifacts", &artifacts)?;
    move_data(&h, "worktrees", &worktrees)?;
    move_data(&h, "ledger", &ledger)?;

    assert!(!h.db_path().exists());
    assert!(!h.data_dir().join("jobs").exists());
    assert!(!h.data_dir().join("worktrees").exists());
    let worktree = worktrees.join("my-repo").join(&id);
    assert_eq!(h.vcs(&worktree, &["status", "--porcelain"])?, "");
    let listed = h.vcs(&h.repo()?, &["worktree", "list", "--porcelain"])?;
    assert!(
        listed.contains(&text(&worktree.canonicalize()?)) && !listed.contains("prunable"),
        "{listed}"
    );
    assert_eq!(artifact_names(&h, &id)?, before);
    let next = h.submit_in_repo("do another thing")?;
    assert_eq!(h.wait_for_end(&next)?["state"], "completed");
    assert!(artifacts.join(&next).is_dir());
    Ok(())
}

#[test]
fn a_move_is_refused_while_the_daemon_uses_the_data() -> TestResult {
    let disk = TempDir::new()?;
    let h = Harness::new()?;
    let id = h.submit_in_repo("do the thing")?;
    h.wait_for_end(&id)?;

    let cli = h.run(&["move", "artifacts", &text(&disk.path().join("a"))])?;

    assert_ne!(cli.code, 0);
    assert!(cli.stderr.contains("in use"), "{}", cli.stderr);
    assert!(h.data_dir().join("jobs").join(&id).is_dir());
    assert!(!disk.path().join("a").exists());
    Ok(())
}

#[test]
fn a_missing_location_stops_the_daemon_instead_of_using_the_data_dir() -> TestResult {
    let disk = TempDir::new()?;
    let h = Harness::new()?.with_env(
        "PIZZA_DELIVERY_ARTIFACTS_DIR",
        &text(&disk.path().join("unmounted")),
    );

    let cli = h.run(&["daemon"])?;

    assert_ne!(cli.code, 0);
    assert!(cli.stderr.contains("unmounted"), "{}", cli.stderr);
    assert!(!h.data_dir().join("jobs").exists());
    Ok(())
}

#[test]
fn low_space_keeps_a_new_job_queued_and_says_why() -> TestResult {
    let h = Harness::new()?.with_env("PIZZA_DELIVERY_DISK_STOP_MB", "1000000000");
    let id = h.submit_in_repo("do the thing")?;
    std::thread::sleep(Duration::from_millis(500));

    let list = h.run(&["status"])?;

    assert!(
        list.stderr.contains("not starting new jobs"),
        "{}",
        list.stderr
    );
    assert_eq!(h.wait_for_state(&id, &["queued"])?["state"], "queued");
    assert!(h.ledger()?.iter().all(|r| r.kind != "stage-claimed"));
    let listing = h.get("/api/jobs")?;
    assert!(listing["notices"][0].is_string(), "{listing}");
    let board = h.get("/api/board")?;
    assert!(
        board["notices"][0]
            .as_str()
            .is_some_and(|n| n.contains("free")),
        "{board}"
    );
    Ok(())
}
