use std::io::ErrorKind;
use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};

use super::*;

fn check(data: &DataDir) -> Result<()> {
    super::check(data, load(data.root())?)
}
use crate::sqlite_store::SqliteStore;

type TestResult = std::result::Result<(), Box<dyn std::error::Error>>;

const GB: u64 = 1 << 30;
const LIMITS: SpaceLimits = SpaceLimits {
    warn: 5 * GB,
    stop: GB,
};

fn plenty(_: &Path) -> std::io::Result<u64> {
    Ok(100 * GB)
}

fn low(_: &Path) -> std::io::Result<u64> {
    Ok(3 * GB)
}

fn full(_: &Path) -> std::io::Result<u64> {
    Ok(GB / 2)
}

fn unreadable(_: &Path) -> std::io::Result<u64> {
    Err(ErrorKind::Other.into())
}

fn move_to(root: &Path, location: Location, to: &Path) -> Result<()> {
    move_data(root, location, to, &mut Vec::new())
}

/// A data directory with an artifact, and somewhere to move it.
fn populated() -> Result<(tempfile::TempDir, PathBuf, PathBuf)> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?.join("data");
    let disk = dir.path().canonicalize()?.join("disk");
    std::fs::create_dir_all(root.join("jobs/a"))?;
    std::fs::create_dir_all(&disk)?;
    std::fs::write(root.join("jobs/a/handoff.md"), "done")?;
    symlink("handoff.md", root.join("jobs/a/latest"))?;
    Ok((dir, root, disk))
}

fn error_of(result: Result<()>) -> String {
    result.err().map(|e| format!("{e:#}")).unwrap_or_default()
}

fn data(root: &Path) -> Result<DataDir> {
    let mut data = DataDir::new(root);
    apply_records(&mut data, &load(root)?, |_| false);
    Ok(data)
}

#[test]
fn low_space_warns_and_less_space_blocks_new_jobs() {
    let data = DataDir::new("/nowhere");
    assert_eq!(health(&data, LIMITS, plenty), Health::default());
    let warned = health(&data, LIMITS, low);
    assert!(!warned.blocked && warned.notices[0].contains("low disk space"));
    let stopped = health(&data, LIMITS, full);
    assert!(stopped.blocked && stopped.notices[0].contains("not starting new jobs"));
    assert_eq!(health(&data, LIMITS, unreadable), Health::default());
}

#[test]
fn a_moved_directory_is_used_and_a_second_move_back_restores_the_default() -> TestResult {
    let (_dir, root, disk) = populated()?;
    let to = disk.join("artifacts");

    move_to(&root, Location::Artifacts, &to)?;

    assert!(!root.join("jobs").exists());
    assert_eq!(data(&root)?.join("jobs/a/latest"), to.join("a/latest"));
    assert_eq!(std::fs::read_to_string(to.join("a/latest"))?, "done");
    check(&data(&root)?)?;

    move_to(&root, Location::Artifacts, &root.join("jobs"))?;

    assert_eq!(data(&root)?, DataDir::new(&root));
    assert_eq!(
        std::fs::read_to_string(root.join("jobs/a/handoff.md"))?,
        "done"
    );
    assert!(!to.exists());
    Ok(())
}

#[test]
fn a_rerun_finishes_a_copy_that_was_interrupted() -> TestResult {
    let (_dir, root, disk) = populated()?;
    let to = disk.join("artifacts");
    std::fs::create_dir_all(to.join("a"))?;
    std::fs::write(
        to.join(".pizza-delivery-copying-artifacts"),
        root.join("jobs").to_string_lossy().as_bytes(),
    )?;
    std::fs::write(to.join("a/handoff.md"), "do")?;
    std::fs::write(to.join("a/stale"), "gone since")?;

    move_to(&root, Location::Artifacts, &to)?;

    assert_eq!(std::fs::read_to_string(to.join("a/handoff.md"))?, "done");
    assert!(!to.join("a/stale").exists());
    Ok(())
}

#[test]
fn a_kill_while_writing_the_marker_leaves_nothing_to_clean_by_hand() -> TestResult {
    let (_dir, root, disk) = populated()?;
    let to = disk.join("artifacts");
    std::fs::create_dir(&to)?;
    std::fs::write(to.join(".pizza-delivery-artifacts.partial"), "")?;
    std::fs::write(to.join(".pizza-delivery-copying-artifacts.partial"), "/so")?;

    move_to(&root, Location::Artifacts, &to)?;

    assert_eq!(std::fs::read_to_string(to.join("a/handoff.md"))?, "done");
    Ok(())
}

#[test]
fn an_old_copy_that_changed_after_the_switch_is_kept_and_blocks_nothing() -> TestResult {
    let (_dir, root, disk) = populated()?;
    let to = disk.join("artifacts");
    // Killed right after the switch, then something wrote to the old place.
    let steps = steps_until_switched()?;
    kill::after(Some(steps));
    let killed = std::panic::catch_unwind(|| move_to(&root, Location::Artifacts, &to));
    kill::after(None);
    assert!(killed.is_err());
    std::fs::write(root.join("jobs/a/handoff.md"), "newer")?;

    check(&data(&root)?)?;
    let mut out = Vec::new();
    move_data(&root, Location::Artifacts, &to, &mut out)?;

    let out = String::from_utf8(out)?;
    assert!(out.contains("it was kept at"), "{out}");
    let kept = load(&root)?["artifacts"].leftovers[0].aside.clone();
    assert!(out.contains(&*kept.to_string_lossy()), "{out}");
    assert_eq!(std::fs::read_to_string(kept.join("a/handoff.md"))?, "newer");
    assert_eq!(std::fs::read_to_string(to.join("a/handoff.md"))?, "done");
    check(&data(&root)?)?;
    let notices = health(&data(&root)?, LIMITS, plenty).notices;
    assert!(notices[0].contains("was kept at"), "{notices:?}");
    // The old place is free again.
    move_to(&root, Location::Artifacts, &root.join("jobs"))?;
    Ok(())
}

/// How many steps an artifacts move takes before the switch is on disk.
fn steps_until_switched() -> Result<usize> {
    for steps in 0..200 {
        let (_dir, root, disk) = populated()?;
        kill::after(Some(steps));
        let to = disk.join("artifacts");
        let _ = std::panic::catch_unwind(|| move_to(&root, Location::Artifacts, &to));
        kill::after(None);
        if load(&root)?.contains_key("artifacts") {
            return Ok(steps);
        }
    }
    bail!("never switched")
}

#[test]
fn a_move_never_takes_another_location_along() -> TestResult {
    let (_dir, root, disk) = populated()?;
    let artifacts = root.join("jobs");
    let refused = error_of(move_to(&root, Location::Logs, &artifacts.join("logs")));
    assert!(refused.contains("artifacts"), "{refused}");
    let refused = error_of(move_to(&root, Location::Ledger, &artifacts));
    assert!(refused.contains("artifacts"), "{refused}");
    symlink(&artifacts, disk.join("link"))?;
    let refused = error_of(move_to(&root, Location::Metrics, &disk.join("link")));
    assert!(refused.contains("artifacts"), "{refused}");

    let logs = disk.join("logs");
    move_to(&root, Location::Logs, &logs)?;
    let refused = error_of(move_to(&root, Location::Artifacts, &logs.join("jobs")));
    assert!(refused.contains("logs"), "{refused}");
    let refused = error_of(move_to(&root, Location::Artifacts, &disk));
    assert!(refused.contains("logs"), "{refused}");

    // The same through settings.
    let mut nested = data(&root)?;
    nested.set(Location::Metrics, logs.join("metrics"));
    std::fs::create_dir(logs.join("metrics"))?;
    let refused = error_of(check(&nested));
    assert!(refused.contains("contain"), "{refused}");
    Ok(())
}

#[test]
fn a_move_is_refused_while_a_process_works_in_the_data() -> TestResult {
    let (_dir, root, disk) = populated()?;
    let to = disk.join("artifacts");
    for (dir, open) in [
        (root.join("jobs/a"), None),
        (disk.clone(), Some(root.join("jobs/a/handoff.md"))),
    ] {
        let mut sleep = std::process::Command::new("sleep");
        sleep.arg("60").current_dir(dir);
        if let Some(file) = open {
            sleep.stdin(File::open(file)?);
        }
        let mut child = sleep.spawn()?;
        let refused = error_of(move_to(&root, Location::Artifacts, &to));
        child.kill()?;
        child.wait()?;
        let named = format!("sleep (pid {})", child.id());
        assert!(refused.contains(&named), "{refused}");
    }
    move_to(&root, Location::Artifacts, &to)?;
    Ok(())
}

#[test]
fn sparse_files_stay_sparse() -> TestResult {
    let (_dir, root, disk) = populated()?;
    let sparse = File::create(root.join("jobs/a/sparse"))?;
    sparse.set_len(64 << 20)?;
    let to = disk.join("artifacts");

    move_to(&root, Location::Artifacts, &to)?;

    let meta = std::fs::metadata(to.join("a/sparse"))?;
    assert_eq!(meta.len(), 64 << 20);
    assert!(meta.blocks() < 2048, "{} blocks", meta.blocks());
    Ok(())
}

#[test]
fn a_destination_without_room_is_refused_before_copying() -> TestResult {
    let (_dir, root, disk) = populated()?;
    let to = disk.join("artifacts");

    let refused = error_of(move_with(
        &root,
        Location::Artifacts,
        &to,
        |_| Ok(10),
        &mut Vec::new(),
    ));

    assert!(refused.contains("not enough space"), "{refused}");
    assert!(!to.join("a").exists() && root.join("jobs/a/handoff.md").exists());
    Ok(())
}

#[test]
fn a_named_pipe_is_refused_by_name() -> TestResult {
    let (_dir, root, disk) = populated()?;
    let pipe = root.join("jobs/a/pipe");
    rustix::fs::mknodat(
        rustix::fs::CWD,
        &pipe,
        rustix::fs::FileType::Fifo,
        rustix::fs::Mode::from_raw_mode(0o600),
        0,
    )?;

    let refused = error_of(move_to(&root, Location::Artifacts, &disk.join("a")));

    assert!(refused.contains("a/pipe is a named pipe"), "{refused}");
    assert!(pipe.symlink_metadata().is_ok());
    Ok(())
}

#[test]
fn absolute_links_into_the_old_place_follow_the_move() -> TestResult {
    let (_dir, root, disk) = populated()?;
    symlink(root.join("jobs/a/handoff.md"), root.join("jobs/a/absolute"))?;
    let to = disk.join("artifacts");

    move_to(&root, Location::Artifacts, &to)?;

    assert_eq!(
        std::fs::read_link(to.join("a/absolute"))?,
        to.join("a/handoff.md")
    );
    assert_eq!(std::fs::read_to_string(to.join("a/absolute"))?, "done");
    Ok(())
}

#[test]
fn a_repository_below_the_old_worktrees_location_is_found_in_the_new_one() -> TestResult {
    let (_dir, root, disk) = populated()?;
    let repo = root.join("worktrees/app/job");
    std::fs::create_dir_all(&repo)?;
    let to = disk.join("worktrees");

    move_to(&root, Location::Worktrees, &to)?;

    assert_eq!(data(&root)?.current(&repo), to.join("app/job"));
    move_to(&root, Location::Worktrees, &root.join("worktrees"))?;
    assert_eq!(data(&root)?.current(to.join("app/job")), repo);
    assert_eq!(data(&root)?.current(&repo), repo);
    Ok(())
}

/// The data of one kind, as a reader sees it.
fn contents(data: &DataDir, location: Location) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    if location == Location::Ledger {
        let conn = Connection::open(data.ledger_db())?;
        let rows = conn
            .prepare("SELECT job_id FROM leases ORDER BY job_id")?
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        return Ok(rows.into_iter().map(|r| (r.into(), Vec::new())).collect());
    }
    fn walk(root: &Path, dir: &Path, found: &mut Vec<(PathBuf, Vec<u8>)>) -> Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let path = entry?.path();
            let name = path.strip_prefix(root)?.to_owned();
            if name.to_string_lossy().starts_with(".pizza-delivery-") {
                continue;
            }
            if path.is_dir() {
                walk(root, &path, found)?;
            } else {
                found.push((name, std::fs::read(&path)?));
            }
        }
        Ok(())
    }
    let mut found = Vec::new();
    walk(data.dir(location), data.dir(location), &mut found)?;
    found.sort();
    Ok(found)
}

/// What a running daemon adds to one kind of data.
fn use_data(data: &DataDir, location: Location, tag: &str) -> Result<()> {
    if location == Location::Ledger {
        drop(SqliteStore::open(&data.ledger_db())?);
        Connection::open(data.ledger_db())?.execute(
            "INSERT INTO leases (stage_id, job_id, holder, expires_ms) VALUES (?1, ?1, 'h', 0)",
            [tag],
        )?;
    } else if location == Location::Worktrees {
        std::fs::write(data.dir(location).join("app/job").join(tag), tag)?;
    } else {
        std::fs::write(data.dir(location).join("a").join(tag), tag)?;
    }
    Ok(())
}

fn git(dir: &Path, args: &[&str]) -> Result<()> {
    let ran = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()?;
    if !ran.status.success() {
        bail!("git {args:?}: {}", String::from_utf8_lossy(&ran.stderr));
    }
    Ok(())
}

/// A data directory holding one kind of data.
fn holding(location: Location) -> Result<(tempfile::TempDir, PathBuf, PathBuf)> {
    let dir = tempfile::tempdir()?;
    let base = dir.path().canonicalize()?;
    let (root, disk) = (base.join("data"), base.join("disk"));
    std::fs::create_dir_all(&root)?;
    std::fs::create_dir_all(&disk)?;
    let data = DataDir::new(&root);
    let home = data.dir(location).to_owned();
    match location {
        Location::Ledger => {}
        Location::Worktrees => {
            let repo = base.join("repo");
            std::fs::create_dir_all(&repo)?;
            git(&repo, &["init", "-q"])?;
            git(&repo, &["commit", "-q", "--allow-empty", "-m", "start"])?;
            let worktree = home.join("app/job");
            git(
                &repo,
                &["worktree", "add", "-q", &worktree.to_string_lossy()],
            )?;
        }
        _ => {
            std::fs::create_dir_all(home.join("a/deep"))?;
            std::fs::write(home.join("a/deep/file"), vec![7; 3 * (1 << 16)])?;
            symlink("deep/file", home.join("a/relative"))?;
            symlink(home.join("a/deep/file"), home.join("a/absolute"))?;
            std::fs::create_dir(home.join("a/locked"))?;
            std::fs::write(home.join("a/locked/file"), "read only")?;
            std::fs::set_permissions(
                home.join("a/locked"),
                std::fs::Permissions::from_mode(0o500),
            )?;
        }
    }
    use_data(&data, location, "first")?;
    Ok((dir, root, disk.join(location.name())))
}

/// Nothing a move made for itself is left anywhere.
fn assert_tidy(dir: &Path) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        for litter in [
            ".pizza-old-",
            ".moved-",
            "moved-",
            "-copying-",
            "pending-move",
            "partial",
        ] {
            assert!(!name.contains(litter), "left behind: {}", path.display());
        }
        if path.is_dir() && !path.is_symlink() && name != ".git" && name != "repo" {
            assert_tidy(&path)?;
        }
    }
    Ok(())
}

/// Kills a move at every step it takes; `back` moves to the default place.
fn killed_at_every_step(location: Location, back: bool) -> Result<()> {
    for steps in 0.. {
        let (dir, root, away) = holding(location)?;
        let home = DataDir::new(&root).dir(location).to_owned();
        if back {
            move_to(&root, location, &away)?;
        }
        let (from, to) = if back { (&away, &home) } else { (&home, &away) };
        let before = contents(&data(&root)?, location)?;

        kill::after(Some(steps));
        let ran = std::panic::catch_unwind(|| move_to(&root, location, to));
        kill::after(None);
        let context = format!("{} back={back} step {steps}", location.name());

        // The daemon starts, has all the data and goes on using it.
        let started = data(&root)?;
        check(&started).with_context(|| context.clone())?;
        assert_eq!(contents(&started, location)?, before, "{context}");
        use_data(&started, location, "second").with_context(|| context.clone())?;
        let expected = contents(&started, location)?;

        move_to(&root, location, to).with_context(|| context.clone())?;

        let moved = data(&root)?;
        check(&moved)?;
        assert_eq!(moved.dir(location), to, "{context}");
        assert_eq!(contents(&moved, location)?, expected, "{context}");
        assert!(
            load(&root)?.values().all(|r| r.leftovers.is_empty()),
            "{context}"
        );
        if location == Location::Ledger {
            assert!(!from.join("ledger.sqlite3").exists(), "{context}");
        } else {
            assert!(!from.exists(), "{context}");
        }
        if location == Location::Worktrees {
            git(&to.join("app/job"), &["status"])?;
            git(&dir.path().join("repo"), &["worktree", "prune"])?;
            git(&to.join("app/job"), &["status"]).with_context(|| context.clone())?;
        }
        assert_tidy(dir.path())?;
        match ran {
            Ok(result) => return result.with_context(|| context),
            Err(_) => assert!(steps < 500, "{context}: the move never ends"),
        }
    }
    Ok(())
}

#[test]
fn a_ledger_move_killed_at_any_step_keeps_the_data_and_can_be_rerun() -> TestResult {
    killed_at_every_step(Location::Ledger, false)?;
    Ok(killed_at_every_step(Location::Ledger, true)?)
}

#[test]
fn an_artifacts_move_killed_at_any_step_keeps_the_data_and_can_be_rerun() -> TestResult {
    killed_at_every_step(Location::Artifacts, false)?;
    Ok(killed_at_every_step(Location::Artifacts, true)?)
}

#[test]
fn a_logs_move_killed_at_any_step_keeps_the_data_and_can_be_rerun() -> TestResult {
    killed_at_every_step(Location::Logs, false)?;
    Ok(killed_at_every_step(Location::Logs, true)?)
}

#[test]
fn a_metrics_move_killed_at_any_step_keeps_the_data_and_can_be_rerun() -> TestResult {
    killed_at_every_step(Location::Metrics, false)?;
    Ok(killed_at_every_step(Location::Metrics, true)?)
}

#[test]
fn a_worktrees_move_killed_at_any_step_keeps_the_data_and_can_be_rerun() -> TestResult {
    killed_at_every_step(Location::Worktrees, false)?;
    Ok(killed_at_every_step(Location::Worktrees, true)?)
}

#[test]
fn a_destination_with_other_files_is_refused() -> TestResult {
    let (_dir, root, disk) = populated()?;
    std::fs::write(disk.join("photo"), "mine")?;

    let refused = error_of(move_to(&root, Location::Artifacts, &disk));

    assert!(refused.contains("not empty"), "{refused}");
    assert!(disk.join("photo").exists() && root.join("jobs/a/handoff.md").exists());
    let inside = error_of(move_to(&root, Location::Artifacts, &root.join("jobs/sub")));
    assert!(inside.contains("contain"), "{inside}");
    Ok(())
}

#[test]
fn an_unmounted_location_is_an_error_and_blocks_new_jobs() -> TestResult {
    let (_dir, root, disk) = populated()?;
    let to = disk.join("artifacts");
    move_to(&root, Location::Artifacts, &to)?;
    // The mount point is still there, without the disk's content.
    std::fs::remove_dir_all(&to)?;
    std::fs::create_dir(&to)?;

    let data = data(&root)?;

    assert!(error_of(check(&data)).contains("mounted"));
    assert!(health(&data, LIMITS, plenty).blocked);
    assert!(!root.join("jobs").exists());
    let again = error_of(move_to(&root, Location::Artifacts, &disk.join("other")));
    assert!(again.contains("mounted"), "{again}");
    Ok(())
}

#[test]
fn a_read_only_location_is_an_error() -> TestResult {
    let (_dir, root, disk) = populated()?;
    let to = disk.join("metrics");
    std::fs::create_dir(&to)?;
    std::fs::set_permissions(&to, std::fs::Permissions::from_mode(0o500))?;
    let mut data = DataDir::new(&root);
    data.set(Location::Metrics, &to);

    let refused = error_of(check(&data));

    std::fs::set_permissions(&to, std::fs::Permissions::from_mode(0o700))?;
    assert!(refused.contains("not writable"), "{refused}");
    Ok(())
}

#[test]
fn a_setting_that_would_leave_data_behind_is_refused() -> TestResult {
    let (_dir, root, disk) = populated()?;
    let mut data = DataDir::new(&root);
    data.set(Location::Artifacts, &disk);

    let refused = error_of(check(&data));

    assert!(refused.contains("still at"), "{refused}");
    Ok(())
}

#[test]
fn the_ledger_is_copied_and_a_move_is_refused_while_it_is_in_use() -> TestResult {
    let (_dir, root, disk) = populated()?;
    let db = root.join("ledger.sqlite3");
    let to = disk.join("ledger");
    drop(SqliteStore::open(&db)?);

    let open = SqliteStore::open(&db)?;
    let refused = error_of(move_to(&root, Location::Artifacts, &disk.join("a")));
    assert!(refused.contains("in use"), "{refused}");
    drop(open);

    let conn = Connection::open(&db)?;
    conn.execute(
        "INSERT INTO leases (stage_id, job_id, holder, expires_ms) VALUES ('s', 'j', 'h', ?1)",
        [i64::MAX],
    )?;
    drop(conn);
    let refused = error_of(move_to(&root, Location::Ledger, &to));
    assert!(refused.contains("still running"), "{refused}");
    assert!(db.exists() && !to.exists());

    let conn = Connection::open(&db)?;
    conn.execute("UPDATE leases SET expires_ms = 0", [])?;
    let before = moving::digest(&conn)?;
    drop(conn);
    move_to(&root, Location::Ledger, &to)?;

    assert!(!db.exists() && root.is_dir());
    assert_eq!(data(&root)?.ledger_db(), to.join("ledger.sqlite3"));
    assert_eq!(
        moving::digest(&Connection::open(to.join("ledger.sqlite3"))?)?,
        before
    );

    move_to(&root, Location::Ledger, &root)?;
    assert!(db.exists() && !to.exists());
    Ok(())
}
