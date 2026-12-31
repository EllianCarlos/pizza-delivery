use std::io::ErrorKind;
use std::os::unix::fs::{symlink, PermissionsExt};

use super::*;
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
    apply_records(&mut data, |_| false)?;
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
        marker(&to, Location::Artifacts),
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
fn a_rerun_finishes_a_removal_that_was_interrupted() -> TestResult {
    let (_dir, root, disk) = populated()?;
    let to = disk.join("artifacts");
    move_to(&root, Location::Artifacts, &to)?;
    // As left by a crash halfway through removing the original.
    std::fs::create_dir_all(root.join("jobs/a"))?;
    std::fs::write(root.join("jobs/a/handoff.md"), "done")?;
    let mut records = load(&root)?;
    if let Some(record) = records.get_mut("artifacts") {
        record.remove_from = Some(root.join("jobs"));
    }
    save(&root, &records)?;
    assert!(error_of(check(&data(&root)?)).contains("interrupted"));

    move_to(&root, Location::Artifacts, &to)?;

    assert!(!root.join("jobs").exists());
    check(&data(&root)?)?;
    Ok(())
}

#[test]
fn nothing_is_removed_when_the_copy_differs() -> TestResult {
    let (_dir, root, disk) = populated()?;
    let to = disk.join("artifacts");
    move_to(&root, Location::Artifacts, &to)?;
    std::fs::create_dir_all(root.join("jobs/a"))?;
    std::fs::write(root.join("jobs/a/handoff.md"), "newer")?;
    let mut records = load(&root)?;
    if let Some(record) = records.get_mut("artifacts") {
        record.remove_from = Some(root.join("jobs"));
    }
    save(&root, &records)?;

    assert!(error_of(move_to(&root, Location::Artifacts, &to)).contains("differs"));

    assert_eq!(
        std::fs::read_to_string(root.join("jobs/a/handoff.md"))?,
        "newer"
    );
    Ok(())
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
    let before = digest(&conn)?;
    drop(conn);
    move_to(&root, Location::Ledger, &to)?;

    assert!(!db.exists() && root.is_dir());
    assert_eq!(data(&root)?.ledger_db(), to.join("ledger.sqlite3"));
    assert_eq!(
        digest(&Connection::open(to.join("ledger.sqlite3"))?)?,
        before
    );

    move_to(&root, Location::Ledger, &root)?;
    assert!(db.exists() && !to.exists());
    Ok(())
}
