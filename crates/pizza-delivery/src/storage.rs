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

use crate::config::Config;

const RECORDS: &str = "locations.json";
const LOCK: &str = "data.lock";

/// What `locations.json` holds for one kind of data.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// Where the data is; `None` for the default place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
    /// Old copies of committed moves that are still on disk.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub leftovers: Vec<Leftover>,
    /// Earlier places, to find repositories recorded below them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub former: Vec<PathBuf>,
    /// Set until git knows that the worktrees moved.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub repair: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Leftover {
    /// Where the data was.
    pub path: PathBuf,
    /// The name it is given on its own disk before it is deleted.
    pub aside: PathBuf,
    /// The file in the data directory listing what was copied.
    pub manifest: String,
    /// A symlink that led to `path`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<PathBuf>,
    /// It differs from what was copied, so only the owner removes it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kept: bool,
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
        moving::step();
        file.write_all(bytes)?;
        file.sync_all()?;
        moving::step();
        std::fs::rename(&partial, path)?;
        moving::step();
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
fn apply_records(data: &mut DataDir, records: &Records, explicit: impl Fn(Location) -> bool) {
    for location in Location::ALL {
        if let Some(record) = records.get(location.name()) {
            if location == Location::Worktrees {
                data.set_former_worktrees(record.former.clone());
            }
            if let Some(path) = record.path.as_ref().filter(|_| !explicit(location)) {
                data.set(location, path.clone());
            }
        }
    }
}

fn marker(dir: &Path, location: Location) -> PathBuf {
    dir.join(format!(".pizza-delivery-{}", location.name()))
}

fn default_dir(data: &DataDir, location: Location) -> PathBuf {
    DataDir::new(data.root()).dir(location).to_owned()
}

/// Files we put into a location for our own bookkeeping.
fn is_ours(name: &std::ffi::OsStr) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    let name = name.strip_suffix(".partial").unwrap_or(name);
    Location::ALL.iter().any(|l| {
        name == format!(".pizza-delivery-{}", l.name())
            || name == format!(".pizza-delivery-copying-{}", l.name())
    })
}

fn has_data(dir: &Path, location: Location) -> bool {
    if location == Location::Ledger {
        return dir.join("ledger.sqlite3").exists();
    }
    std::fs::read_dir(dir).is_ok_and(|entries| entries.flatten().any(|e| !is_ours(&e.file_name())))
}

/// `path` with symlinks resolved as far as it exists.
fn resolve_deep(path: &Path) -> PathBuf {
    for existing in path.ancestors() {
        if let Ok(real) = existing.canonicalize() {
            return match path.strip_prefix(existing) {
                Ok(rest) if !rest.as_os_str().is_empty() => real.join(rest),
                _ => real,
            };
        }
    }
    path.to_owned()
}

fn overlaps(a: &Path, b: &Path) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

/// No location may be, hold or lie inside another one: a move of one would
/// take the other along.
fn refuse_nesting(data: &DataDir) -> Result<()> {
    let root = resolve_deep(data.root());
    let dirs = Location::ALL.map(|l| (l, resolve_deep(data.dir(l))));
    for (n, (location, dir)) in dirs.iter().enumerate() {
        if *location != Location::Ledger && root.starts_with(dir) {
            bail!(
                "{} location {} must not hold the data directory",
                location.name(),
                dir.display()
            );
        }
        for (other, second) in &dirs[n + 1..] {
            // The data directory itself is where the ledger lives by default.
            if (*location == Location::Ledger && *dir == root) || !overlaps(dir, second) {
                continue;
            }
            bail!(
                "{} and {} must not share or contain one another: {} and {}",
                location.name(),
                other.name(),
                dir.display(),
                second.display()
            );
        }
    }
    Ok(())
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

/// Validate the configured locations and report which ones need registering.
fn validate(data: &DataDir, records: &Records) -> Result<Vec<Location>> {
    refuse_nesting(data)?;
    let mut new_locations = Vec::new();
    for location in Location::ALL {
        let name = location.name();
        let dir = data.dir(location);
        let default = default_dir(data, location);
        if let Some(path) = records.get(name).and_then(|r| r.path.as_ref()) {
            if path != dir {
                bail!(
                    "{name} data is at {}, but {} says {}; unset it, or run `pizza-delivery move {name} {}`",
                    path.display(),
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
            new_locations.push(location);
        }
    }
    Ok(new_locations)
}

fn resolve_locations(config: &Config, records: &Records) -> DataDir {
    let mut data = config.locations.clone();
    apply_records(&mut data, records, |location| {
        config.explicit_locations.contains(&location)
    });
    data
}

/// Autostart checks locations under the data lock before launching a daemon.
pub fn preflight(config: &Config) -> Result<()> {
    let _data = lock(&config.data_dir, FlockOperation::NonBlockingLockShared)?;
    let records = load(&config.data_dir)?;
    validate(&resolve_locations(config, &records), &records)?;
    Ok(())
}

fn check(data: &DataDir, mut records: Records) -> Result<()> {
    let before = records.clone();
    for location in validate(data, &records)? {
        let dir = data.dir(location);
        write_durably(&marker(dir, location), b"")?;
        records.entry(location.name().to_owned()).or_default().path = Some(dir.to_owned());
    }
    // A move killed right after its switch leaves git to be told.
    moving::repair(data, &mut records, &mut std::io::stderr())?;
    if records != before {
        std::fs::create_dir_all(data.root())?;
        save(data.root(), &records)?;
    }
    Ok(())
}

/// Why some location that was moved cannot be used now.
pub fn location_problem(data: &DataDir) -> Option<String> {
    Location::ALL.into_iter().find_map(|location| {
        let dir = data.dir(location);
        (dir != default_dir(data, location))
            .then(|| unusable(dir, location))
            .flatten()
    })
}

/// Creates a directory. Below a moved location this never creates the location
/// itself, which would put its data on the disk the mount point is on.
pub fn create_dir(data: &DataDir, dir: &Path) -> Result<()> {
    let moved = Location::ALL
        .into_iter()
        .find(|l| dir.starts_with(data.dir(*l)) && data.dir(*l) != default_dir(data, *l));
    let Some(location) = moved else {
        return std::fs::create_dir_all(dir)
            .with_context(|| format!("cannot create {}", dir.display()));
    };
    if let Some(problem) = unusable(data.dir(location), location) {
        bail!(problem);
    }
    let mut path = data.dir(location).to_owned();
    for part in dir
        .strip_prefix(&path)
        .unwrap_or(Path::new(""))
        .components()
    {
        path.push(part);
        match std::fs::create_dir(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e).with_context(|| format!("cannot create {}", path.display())),
        }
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
                    .push(format!("{problem}: jobs wait until it is back"));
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
    health.notices.extend(old_copies(data));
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

/// Old copies a move left on disk, which take up space until removed.
fn old_copies(data: &DataDir) -> Vec<String> {
    let records = load(data.root()).unwrap_or_default();
    let mut notices = Vec::new();
    for location in Location::ALL {
        let Some(record) = records.get(location.name()) else {
            continue;
        };
        for leftover in &record.leftovers {
            let name = location.name();
            let at = if leftover.aside.exists() {
                &leftover.aside
            } else if location != Location::Ledger && leftover.path.exists() {
                &leftover.path
            } else {
                continue;
            };
            let at = at.display();
            notices.push(if leftover.kept {
                format!("an old copy of {name} differs from what was moved and was kept at {at}")
            } else {
                format!(
                    "an old copy of {name} is at {at}; `pizza-delivery move {name} {}` removes it",
                    data.dir(location).display()
                )
            });
        }
    }
    notices
}

/// Held while the data is in use (shared) or being moved (exclusive).
pub struct DataLock {
    file: File,
}

impl Drop for DataLock {
    /// Unlocked by hand: a child being spawned briefly shares the open file,
    /// and closing ours alone would leave the lock held until it execs.
    fn drop(&mut self) {
        let _ = rustix::fs::flock(&self.file, FlockOperation::Unlock);
    }
}

fn lock(root: &Path, operation: FlockOperation) -> Result<DataLock> {
    std::fs::create_dir_all(root).context("create data directory")?;
    lock_file(&root.join(LOCK), operation)
}

fn lock_file(path: &Path, operation: FlockOperation) -> Result<DataLock> {
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .with_context(|| format!("cannot open {}", path.display()))?;
    rustix::fs::flock(&file, operation).map_err(|_| {
        anyhow!("the data is in use by a daemon, a conciliate run or a move; stop it first")
    })?;
    Ok(DataLock { file })
}

/// A shared data lock excludes moves for the lifetime of the caller. The
/// registry lock serializes startup changes between concurrent data users.
pub fn begin_use(config: &Config) -> Result<(Config, DataLock)> {
    let data = lock(&config.data_dir, FlockOperation::NonBlockingLockShared)?;
    let _registry = lock_file(
        &config.data_dir.join("locations.lock"),
        FlockOperation::LockExclusive,
    )?;
    let mut config = config.clone();
    let records = load(&config.data_dir)?;
    config.locations = resolve_locations(&config, &records);
    check(&config.locations, records)?;
    Ok((config, data))
}

#[path = "storage_move.rs"]
mod moving;
pub use moving::move_data;
#[cfg(test)]
use moving::{kill, move_with};

#[cfg(test)]
#[path = "storage_tests.rs"]
mod tests;
