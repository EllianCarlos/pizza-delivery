//! The filesystem side of data locations: startup checks, free space, and
//! the `move` command.
//!
//! `<data dir>/locations.json` remembers where each kind of data was last
//! used, so a move needs no new settings and an unmounted disk is noticed
//! instead of being replaced by an empty directory on the main one.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, Context, Result};
use pizza_delivery_core::storage::{space, DataDir, Location, Space, SpaceLimits};
use rusqlite::Connection;
use rustix::fs::{FlockOperation, StatVfsMountFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const RECORDS: &str = "locations.json";
const LOCK: &str = "data.lock";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub path: PathBuf,
    /// Set while a verified move still has to remove the original.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remove_from: Option<PathBuf>,
}

type Records = BTreeMap<String, Record>;

fn load(root: &Path) -> Result<Records> {
    let path = root.join(RECORDS);
    match std::fs::read(&path) {
        Ok(bytes) => {
            serde_json::from_slice(&bytes).with_context(|| format!("unreadable {}", path.display()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Records::new()),
        Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
    }
}

fn save(root: &Path, records: &Records) -> Result<()> {
    write_durably(&root.join(RECORDS), &serde_json::to_vec_pretty(records)?)
}

fn write_durably(path: &Path, bytes: &[u8]) -> Result<()> {
    let partial = path.with_extension("partial");
    let write = || -> std::io::Result<()> {
        let mut file = File::create(&partial)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        std::fs::rename(&partial, path)?;
        sync_parent(path)
    };
    write().with_context(|| format!("cannot write {}", path.display()))
}

fn sync_parent(path: &Path) -> std::io::Result<()> {
    match path.parent() {
        Some(parent) => File::open(parent)?.sync_all(),
        None => Ok(()),
    }
}

/// Points every location without an explicit setting at where it was last used.
pub fn apply_records(data: &mut DataDir, explicit: impl Fn(Location) -> bool) -> Result<()> {
    let records = load(data.root())?;
    for location in Location::ALL {
        if let Some(record) = records.get(location.name()) {
            if !explicit(location) {
                data.set(location, record.path.clone());
            }
        }
    }
    Ok(())
}

fn marker(dir: &Path, location: Location) -> PathBuf {
    dir.join(format!(".pizza-delivery-{}", location.name()))
}

fn default_dir(data: &DataDir, location: Location) -> PathBuf {
    DataDir::new(data.root()).dir(location).to_owned()
}

fn has_data(dir: &Path, location: Location) -> bool {
    if location == Location::Ledger {
        return dir.join("ledger.sqlite3").exists();
    }
    std::fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_some())
}

/// Why `dir` cannot be written, if it cannot.
fn unwritable(dir: &Path) -> Option<&'static str> {
    let read_only =
        rustix::fs::statvfs(dir).is_ok_and(|s| s.f_flag.contains(StatVfsMountFlags::RDONLY));
    if read_only || rustix::fs::access(dir, rustix::fs::Access::WRITE_OK).is_err() {
        return Some("is not writable");
    }
    None
}

/// Why a location that is not the default one cannot be used.
fn unusable(dir: &Path, location: Location) -> Option<String> {
    let problem = if !dir.is_dir() {
        "is missing (is the disk mounted?)"
    } else if !marker(dir, location).is_file() {
        "does not hold the data put there before (is the disk mounted?)"
    } else {
        unwritable(dir)?
    };
    Some(format!(
        "{} location {} {problem}",
        location.name(),
        dir.display()
    ))
}

/// Refuses to use the data when a location is wrong, and remembers new ones.
/// Run by everything that writes data, before it writes.
pub fn check(data: &DataDir) -> Result<()> {
    let mut records = load(data.root())?;
    let mut changed = false;
    for location in Location::ALL {
        let name = location.name();
        let dir = data.dir(location);
        let default = default_dir(data, location);
        if location != Location::Ledger {
            if let Some(other) = Location::ALL
                .into_iter()
                .find(|o| *o != location && *o != Location::Ledger && data.dir(*o) == dir)
            {
                bail!(
                    "{name} and {} must not share {}",
                    other.name(),
                    dir.display()
                );
            }
        }
        if let Some(record) = records.get(name) {
            if record.remove_from.is_some() {
                bail!(
                    "a move of {name} was interrupted; run `pizza-delivery move {name} {}` to finish it",
                    record.path.display()
                );
            }
            if record.path != dir {
                bail!(
                    "{name} data is at {}, but {} says {}; unset it, or run `pizza-delivery move {name} {}`",
                    record.path.display(),
                    location.env_key(),
                    dir.display(),
                    dir.display()
                );
            }
            if let Some(problem) = unusable(dir, location) {
                bail!(problem);
            }
        } else if dir != default {
            if has_data(&default, location) {
                bail!(
                    "{name} data is still at {}; run `pizza-delivery move {name} {}` first",
                    default.display(),
                    dir.display()
                );
            }
            if !dir.is_dir() {
                bail!(
                    "{name} location {} is missing: create it, or mount its disk",
                    dir.display()
                );
            }
            if let Some(problem) = unwritable(dir) {
                bail!("{name} location {} {problem}", dir.display());
            }
            write_durably(&marker(dir, location), b"")?;
            records.insert(
                name.to_owned(),
                Record {
                    path: dir.to_owned(),
                    remove_from: None,
                },
            );
            changed = true;
        }
    }
    if changed {
        std::fs::create_dir_all(data.root())?;
        save(data.root(), &records)?;
    }
    Ok(())
}

/// How full a filesystem is; injected so tests need no full disk.
pub type FreeBytes = fn(&Path) -> std::io::Result<u64>;

pub fn free_bytes(path: &Path) -> std::io::Result<u64> {
    let stat = rustix::fs::statvfs(path)?;
    Ok(stat.f_bavail.saturating_mul(stat.f_frsize))
}

/// What the owner should know about the disks, and whether new jobs may start.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Health {
    pub notices: Vec<String>,
    pub blocked: bool,
}

pub fn health(data: &DataDir, limits: SpaceLimits, free: FreeBytes) -> Health {
    let mut health = Health::default();
    let mut tightest: Option<(u64, &Path)> = None;
    for location in Location::ALL {
        let dir = data.dir(location);
        if dir != default_dir(data, location) {
            if let Some(problem) = unusable(dir, location) {
                health.blocked = true;
                health
                    .notices
                    .push(format!("{problem}: not starting new jobs"));
                continue;
            }
        }
        // A default location may not exist yet; measure where it will be.
        let Some(existing) = dir.ancestors().find(|p| p.exists()) else {
            continue;
        };
        if let Ok(bytes) = free(existing) {
            if !matches!(tightest, Some((least, _)) if least <= bytes) {
                tightest = Some((bytes, dir));
            }
        }
    }
    if let Some((bytes, dir)) = tightest {
        let found = format!("{} MB free for {}", bytes >> 20, dir.display());
        match space(bytes, limits) {
            Space::Enough => {}
            Space::Low => health.notices.push(format!("low disk space: {found}")),
            Space::TooLow => {
                health.blocked = true;
                health.notices.push(format!(
                    "only {found} (limit {} MB): not starting new jobs; running jobs continue",
                    limits.stop >> 20
                ));
            }
        }
    }
    health
}

/// Held while the data is in use (shared) or being moved (exclusive).
pub struct DataLock {
    _file: File,
}

fn lock(root: &Path, operation: FlockOperation) -> Result<DataLock> {
    std::fs::create_dir_all(root).context("create data directory")?;
    let path = root.join(LOCK);
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .with_context(|| format!("cannot open {}", path.display()))?;
    rustix::fs::flock(&file, operation).map_err(|_| {
        anyhow!("the data is in use by a daemon, a conciliate run or a move; stop it first")
    })?;
    Ok(DataLock { _file: file })
}

pub fn lock_for_use(root: &Path) -> Result<DataLock> {
    lock(root, FlockOperation::NonBlockingLockShared)
}

/// Takes the ledger for ourselves. This also catches a daemon of an older
/// version, which holds no data lock but keeps the database open.
fn quiesce(db: &Path) -> Result<Connection> {
    let conn = Connection::open(db)?;
    conn.busy_timeout(Duration::from_millis(200))?;
    conn.pragma_update(None, "locking_mode", "EXCLUSIVE")?;
    conn.execute_batch("BEGIN EXCLUSIVE; COMMIT; PRAGMA wal_checkpoint(TRUNCATE);")
        .context("the ledger is in use; stop the daemon first")?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
    let running: i64 = conn.query_row(
        "SELECT COUNT(*) FROM leases WHERE expires_ms > ?1",
        [now],
        |r| r.get(0),
    )?;
    if running > 0 {
        bail!("jobs are still running (the ledger is in use); wait for them or cancel them");
    }
    Ok(conn)
}

/// Every table's rows, hashed, to compare a copy with its source.
fn digest(conn: &Connection) -> Result<Vec<u8>> {
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut hash = Sha256::new();
    for table in tables {
        hash.update(table.as_bytes());
        let mut statement = conn.prepare(&format!("SELECT * FROM \"{table}\""))?;
        let columns = statement.column_count();
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            for column in 0..columns {
                let value = format!("{:?}", row.get_ref(column)?);
                hash.update(value.len().to_le_bytes());
                hash.update(value.as_bytes());
            }
        }
    }
    Ok(hash.finalize().to_vec())
}

fn same_ledger(source: &Connection, copy: &Path) -> Result<()> {
    let copy = Connection::open(copy)?;
    let integrity: String = copy.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if integrity != "ok" || digest(source)? != digest(&copy)? {
        bail!("the ledger copy does not match the original; nothing was removed");
    }
    Ok(())
}

fn copy_ledger(source: &Connection, to: &Path) -> Result<()> {
    let partial = to.with_extension("partial");
    let target = to.to_owned();
    for stale in [&partial, &target] {
        for suffix in ["", "-wal", "-shm"] {
            remove_if_there(&with_suffix(stale, suffix))?;
        }
    }
    {
        let mut copy = Connection::open(&partial)?;
        let backup = rusqlite::backup::Backup::new(source, &mut copy)?;
        backup.run_to_completion(1024, Duration::ZERO, None)?;
    }
    same_ledger(source, &partial)?;
    File::open(&partial)?.sync_all()?;
    std::fs::rename(&partial, to)?;
    sync_parent(to)?;
    Ok(())
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

fn remove_if_there(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).with_context(|| format!("cannot remove {}", path.display()))
        }
        _ => Ok(()),
    }
}

/// The entries of a tree directory, without this location's own marker at the
/// top, and without sockets and pipes, which only a running process can use.
fn entries(
    dir: &Path,
    skip: Option<&Path>,
) -> Result<BTreeMap<std::ffi::OsString, std::fs::Metadata>> {
    let mut found = BTreeMap::new();
    let read = std::fs::read_dir(dir).with_context(|| format!("cannot read {}", dir.display()))?;
    for entry in read {
        let entry = entry?;
        let meta = entry.metadata()?;
        let kind = meta.file_type();
        let marker = skip.is_some_and(|s| s.file_name() == Some(&entry.file_name()));
        if !marker && (kind.is_dir() || kind.is_file() || kind.is_symlink()) {
            found.insert(entry.file_name(), meta);
        }
    }
    Ok(found)
}

fn same_file(a: &Path, b: &Path) -> Result<bool> {
    let (Ok(meta_a), Ok(meta_b)) = (std::fs::symlink_metadata(a), std::fs::symlink_metadata(b))
    else {
        return Ok(false);
    };
    if !meta_b.is_file()
        || meta_a.len() != meta_b.len()
        || meta_a.permissions().mode() != meta_b.permissions().mode()
    {
        return Ok(false);
    }
    let (mut a, mut b) = (File::open(a)?, File::open(b)?);
    let (mut buf_a, mut buf_b) = (vec![0; 1 << 16], vec![0; 1 << 16]);
    loop {
        let n = a.read(&mut buf_a)?;
        if n == 0 {
            return Ok(b.read(&mut buf_b)? == 0);
        }
        if b.read_exact(&mut buf_b[..n]).is_err() || buf_a[..n] != buf_b[..n] {
            return Ok(false);
        }
    }
}

fn same_link(a: &Path, b: &Path) -> bool {
    matches!((std::fs::read_link(a), std::fs::read_link(b)), (Ok(a), Ok(b)) if a == b)
}

fn set_mode(path: &Path, mode: u32) -> Result<()> {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
        .with_context(|| format!("cannot set permissions of {}", path.display()))
}

fn remove_entry(path: &Path) -> Result<()> {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return Ok(());
    };
    if !meta.is_dir() {
        return remove_if_there(path);
    }
    set_mode(path, meta.permissions().mode() | 0o700)?;
    for entry in std::fs::read_dir(path)? {
        remove_entry(&entry?.path())?;
    }
    std::fs::remove_dir(path).with_context(|| format!("cannot remove {}", path.display()))
}

/// Makes `to` mirror `from`. Files already copied are left alone, so a rerun
/// picks up where an interrupted one stopped.
fn copy_tree(from: &Path, to: &Path, skip: Option<&Path>) -> Result<()> {
    let wanted = entries(from, skip)?;
    for name in entries(to, skip)?.keys() {
        if !wanted.contains_key(name) {
            remove_entry(&to.join(name))?;
        }
    }
    for (name, meta) in wanted {
        let (source, target) = (from.join(&name), to.join(&name));
        let present = std::fs::symlink_metadata(&target).ok();
        let kind = meta.file_type();
        if present.as_ref().is_some_and(|p| {
            p.file_type() != kind || (kind.is_symlink() && !same_link(&source, &target))
        }) {
            remove_entry(&target)?;
        }
        if kind.is_dir() {
            if target.is_dir() {
                set_mode(&target, meta.permissions().mode() | 0o700)?;
            } else {
                std::fs::create_dir(&target)?;
            }
            copy_tree(&source, &target, None)?;
            set_mode(&target, meta.permissions().mode())?;
        } else if kind.is_symlink() {
            if std::fs::symlink_metadata(&target).is_err() {
                std::os::unix::fs::symlink(std::fs::read_link(&source)?, &target)?;
            }
        } else if !same_file(&source, &target)? {
            let partial = with_suffix(&target, ".pizza-partial");
            remove_if_there(&partial)?;
            std::fs::copy(&source, &partial)
                .with_context(|| format!("cannot copy {}", source.display()))?;
            File::open(&partial)?.sync_all()?;
            std::fs::rename(&partial, &target)?;
        }
    }
    File::open(to)?.sync_all()?;
    Ok(())
}

/// Every entry under `from` exists in `to` with the same content.
fn verify_tree(from: &Path, to: &Path, skip: Option<&Path>) -> Result<()> {
    for (name, meta) in entries(from, skip)? {
        let (source, target) = (from.join(&name), to.join(&name));
        let kind = meta.file_type();
        let same = if kind.is_dir() {
            if target.is_dir() {
                verify_tree(&source, &target, None)?;
                true
            } else {
                false
            }
        } else if kind.is_symlink() {
            same_link(&source, &target)
        } else {
            same_file(&source, &target)?
        };
        if !same {
            bail!(
                "{} differs from {}; nothing was removed",
                target.display(),
                source.display()
            );
        }
    }
    Ok(())
}

/// Points each repository's record of a moved worktree at its new place.
fn repair_worktrees(dir: &Path, out: &mut dyn Write) -> Result<()> {
    for repo in std::fs::read_dir(dir)? {
        let repo = repo?.path();
        if !repo.is_dir() {
            continue;
        }
        for job in std::fs::read_dir(&repo)? {
            let worktree = job?.path();
            let Ok(link) = std::fs::read_to_string(worktree.join(".git")) else {
                continue;
            };
            let Some(admin) = link.trim().strip_prefix("gitdir: ") else {
                continue;
            };
            let admin = worktree.join(admin);
            if !admin.is_dir() {
                writeln!(
                    out,
                    "warning: {} belongs to a repository that no longer knows it",
                    worktree.display()
                )?;
                continue;
            }
            let repair = std::process::Command::new("git")
                .arg("-C")
                .arg(&worktree)
                .args(["worktree", "repair"])
                .output()
                .context("cannot run git")?;
            let back = std::fs::read_to_string(admin.join("gitdir")).unwrap_or_default();
            let points_here = admin.join(back.trim()).canonicalize().ok()
                == worktree.join(".git").canonicalize().ok();
            if !repair.status.success() || !points_here {
                bail!(
                    "git could not repair the worktree {}: {}",
                    worktree.display(),
                    String::from_utf8_lossy(&repair.stderr).trim()
                );
            }
        }
    }
    Ok(())
}

/// Where `path` will really be, without requiring it to exist yet. The parent
/// must exist, so an unmounted disk is never recreated on the main one.
fn resolve(path: &Path) -> Result<PathBuf> {
    if let Ok(real) = path.canonicalize() {
        return Ok(real);
    }
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        bail!("{} is not a usable destination", path.display());
    };
    let parent = parent.canonicalize().with_context(|| {
        format!(
            "{} is missing: create it, or mount its disk",
            parent.display()
        )
    })?;
    Ok(parent.join(name))
}

/// Removes the original of a verified move, then forgets that it was pending.
fn finish(
    data: &DataDir,
    location: Location,
    records: &mut Records,
    ledger: Option<Connection>,
    out: &mut dyn Write,
) -> Result<()> {
    let name = location.name();
    let Some(record) = records.get(name).cloned() else {
        return Ok(());
    };
    let Some(from) = &record.remove_from else {
        return Ok(());
    };
    if let Some(problem) = unusable(&record.path, location) {
        bail!("{problem}; the original at {} was kept", from.display());
    }
    if location == Location::Ledger {
        let old = from.join("ledger.sqlite3");
        if old.exists() {
            let source = match ledger {
                Some(conn) => conn,
                None => quiesce(&old)?,
            };
            same_ledger(&source, &record.path.join("ledger.sqlite3"))?;
        }
        for suffix in ["-shm", "-wal", ""] {
            remove_if_there(&with_suffix(&old, suffix))?;
        }
        // Gone with the data when moving out of a directory of its own.
        if from != data.root() {
            remove_if_there(&marker(from, location))?;
            let _ = std::fs::remove_dir(from);
        }
    } else {
        if location == Location::Worktrees {
            repair_worktrees(&record.path, out)?;
        }
        if from.exists() {
            verify_tree(from, &record.path, Some(&marker(from, location)))?;
            remove_entry(from)?;
        }
    }
    if record.path == default_dir(data, location) {
        records.remove(name);
        remove_if_there(&marker(&record.path, location))?;
    } else if let Some(record) = records.get_mut(name) {
        record.remove_from = None;
    }
    save(data.root(), records)
}

/// `pizza-delivery move <what> <dir>`: copy, verify, switch, then remove.
/// `root` is the data directory; rerunning after an interruption is safe.
pub fn move_data(root: &Path, location: Location, to: &Path, out: &mut dyn Write) -> Result<()> {
    let _lock = lock(root, FlockOperation::NonBlockingLockExclusive)?;
    let name = location.name();
    let mut data = DataDir::new(root);
    apply_records(&mut data, |_| false)?;
    let mut records = load(root)?;

    let db = data.ledger_db();
    let ledger = db.exists().then(|| quiesce(&db)).transpose()?;

    // An earlier move that was interrupted after verification comes first.
    let pending = records.get(name).is_some_and(|r| r.remove_from.is_some());
    if pending {
        finish(&data, location, &mut records, None, out)?;
    }

    let from = data.dir(location).to_owned();
    let to = resolve(&std::path::absolute(to)?)?;
    let real_from = from.canonicalize().unwrap_or_else(|_| from.clone());
    if real_from == to {
        writeln!(out, "{name} is at {}", to.display())?;
        return Ok(());
    }
    if records.contains_key(name) {
        if let Some(problem) = unusable(&from, location) {
            bail!(problem);
        }
    }
    let real_root = root.canonicalize()?;
    if location != Location::Ledger {
        if to.starts_with(&real_from) || real_from.starts_with(&to) || real_root.starts_with(&to) {
            bail!(
                "{} and {} must not contain one another",
                from.display(),
                to.display()
            );
        }
        if let Some(other) = Location::ALL
            .into_iter()
            .find(|o| *o != location && *o != Location::Ledger && data.dir(*o) == to)
        {
            bail!("{} already holds {}", to.display(), other.name());
        }
    }
    // The default location is recorded as such, however it was spelled.
    let default = default_dir(&data, location);
    let to = if resolve(&default).is_ok_and(|d| d == to) {
        default
    } else {
        to
    };

    let source_note = from.to_string_lossy().into_owned();
    let resumed = std::fs::read_to_string(marker(&to, location)).is_ok_and(|s| s == source_note);
    let occupied = if location == Location::Ledger {
        to.join("ledger.sqlite3").exists()
    } else {
        has_data(&to, location)
    };
    if occupied && !resumed {
        bail!("{} is not empty; choose an empty directory", to.display());
    }
    if !to.is_dir() {
        std::fs::create_dir(&to).with_context(|| format!("cannot create {}", to.display()))?;
    }
    write_durably(&marker(&to, location), source_note.as_bytes())?;

    if location == Location::Ledger {
        if let Some(source) = &ledger {
            copy_ledger(source, &to.join("ledger.sqlite3"))?;
        }
    } else if real_from.is_dir() {
        let skip = marker(&real_from, location);
        copy_tree(&real_from, &to, Some(&skip))?;
        verify_tree(&real_from, &to, Some(&skip))?;
    }

    records.insert(
        name.to_owned(),
        Record {
            path: to.clone(),
            remove_from: Some(real_from.clone()),
        },
    );
    save(root, &records)?;
    finish(
        &data,
        location,
        &mut records,
        ledger.filter(|_| location == Location::Ledger),
        out,
    )?;
    // A location that was reached through a symlink leaves the link behind.
    if std::fs::symlink_metadata(&from).is_ok_and(|m| m.is_symlink()) && from != to {
        remove_if_there(&from)?;
    }
    writeln!(
        out,
        "moved {name} from {} to {}",
        from.display(),
        to.display()
    )?;
    Ok(())
}

#[cfg(test)]
#[path = "storage_tests.rs"]
mod tests;
