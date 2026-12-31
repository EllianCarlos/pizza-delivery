//! The `move` command.
//!
//! The atomic switch of `locations.json` is the single commit point. Before it
//! the old place is the truth: whatever is half-copied at the destination was
//! made by us, is recognised by a marker, and a rerun discards it. After it the
//! new place is the truth: the old copy is only leftovers, never needed, and
//! removed only while nothing in it differs from what was copied.

use std::ffi::OsStr;
use std::io::{Seek, SeekFrom};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{symlink, FileTypeExt, MetadataExt};

use super::*;

/// What one file, directory or link of a location held when it was copied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
enum Item {
    Dir { mode: u32 },
    File { mode: u32, len: u64, hash: Vec<u8> },
    Link { target: Vec<u8> },
}

/// Relative path to item; a path sorts after its parent.
type Manifest = BTreeMap<PathBuf, Item>;

const PENDING_MANIFEST: &str = ".pizza-delivery-pending-move.json";
const CHUNK: usize = 1 << 16;
const LEDGER_FILES: [&str; 3] = ["ledger.sqlite3", "ledger.sqlite3-wal", "ledger.sqlite3-shm"];

/// Marks a point where a move may be killed, so that tests can kill it there.
pub(super) fn step() {
    #[cfg(test)]
    kill::step();
}

fn copying_marker(dir: &Path, location: Location) -> PathBuf {
    dir.join(format!(".pizza-delivery-copying-{}", location.name()))
}

/// Reads a file in chunks, giving its hash and how many bytes are not holes.
fn hash_file(file: &mut File) -> std::io::Result<(Vec<u8>, u64)> {
    let mut hash = Sha256::new();
    let mut solid = 0;
    let mut buffer = vec![0; CHUNK];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            return Ok((hash.finalize().to_vec(), solid));
        }
        hash.update(&buffer[..read]);
        if buffer[..read].iter().any(|b| *b != 0) {
            solid += read as u64;
        }
    }
}

fn file_item(path: &Path) -> Result<(Item, u64)> {
    let read = || -> std::io::Result<(Item, u64)> {
        let mut file = File::open(path)?;
        let meta = file.metadata()?;
        let (hash, solid) = hash_file(&mut file)?;
        let item = Item::File {
            mode: meta.mode(),
            len: meta.len(),
            hash,
        };
        Ok((item, solid))
    };
    read().with_context(|| format!("cannot read {}", path.display()))
}

/// Everything below `root`, and the space a copy of it needs.
fn scan(root: &Path) -> Result<(Manifest, u64)> {
    fn walk(root: &Path, relative: &Path, found: &mut Manifest, bytes: &mut u64) -> Result<()> {
        let dir = root.join(relative);
        let listing =
            std::fs::read_dir(&dir).with_context(|| format!("cannot read {}", dir.display()))?;
        for entry in listing {
            let entry = entry?;
            if relative.as_os_str().is_empty() && is_ours(&entry.file_name()) {
                continue;
            }
            let path = entry.path();
            let name = relative.join(entry.file_name());
            let meta = entry.metadata()?;
            let kind = meta.file_type();
            *bytes += 4096;
            if kind.is_dir() {
                found.insert(name.clone(), Item::Dir { mode: meta.mode() });
                walk(root, &name, found, bytes)?;
            } else if kind.is_symlink() {
                let target = std::fs::read_link(&path)?.into_os_string().into_vec();
                found.insert(name, Item::Link { target });
            } else if kind.is_file() {
                let (item, solid) = file_item(&path)?;
                *bytes += solid;
                found.insert(name, item);
            } else {
                let what = if kind.is_fifo() {
                    "a named pipe"
                } else if kind.is_socket() {
                    "a socket"
                } else {
                    "a device"
                };
                bail!(
                    "{} is {what}, which cannot be copied; remove it and move again",
                    path.display()
                );
            }
        }
        Ok(())
    }
    let mut found = Manifest::new();
    let mut bytes = 0;
    walk(root, Path::new(""), &mut found, &mut bytes)?;
    Ok((found, bytes))
}

/// The processes working below a place: their directory or an open file.
fn users(inside: impl Fn(&Path) -> bool) -> Vec<String> {
    let mut found = Vec::new();
    let Ok(processes) = std::fs::read_dir("/proc") else {
        return found;
    };
    for process in processes.flatten() {
        let Some(pid) = process
            .file_name()
            .to_str()
            .and_then(|n| n.parse::<u32>().ok())
        else {
            continue;
        };
        if pid == std::process::id() {
            continue;
        }
        let dir = process.path();
        let open = std::fs::read_dir(dir.join("fd"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|fd| fd.path());
        let works = std::iter::once(dir.join("cwd"))
            .chain(open)
            .any(|link| std::fs::read_link(link).is_ok_and(|target| inside(&target)));
        if works {
            let name = std::fs::read_to_string(dir.join("comm")).unwrap_or_default();
            found.push(format!("{} (pid {pid})", name.trim()));
        }
    }
    found
}

fn refuse_users(location: Location, from: &Path) -> Result<()> {
    let found = if location == Location::Ledger {
        let files = LEDGER_FILES.map(|f| from.join(f));
        users(|path| files.iter().any(|f| f == path))
    } else {
        users(|path| path.starts_with(from))
    };
    if !found.is_empty() {
        bail!(
            "{} data at {} is in use by {}; stop them first",
            location.name(),
            from.display(),
            found.join(", ")
        );
    }
    Ok(())
}

/// Where a link that pointed into the old place has to point now.
fn retarget(target: &[u8], olds: &[&Path], new: &Path) -> PathBuf {
    let target = PathBuf::from(OsStr::from_bytes(target));
    if target.is_absolute() {
        let resolved = resolve_deep(&target);
        for (path, old) in olds
            .iter()
            .flat_map(|old| [(&target, old), (&resolved, old)])
        {
            if let Ok(rest) = path.strip_prefix(old) {
                return new.join(rest);
            }
        }
    }
    target
}

/// Copies a file, leaving runs of zeros as holes.
fn copy_file(from: &Path, to: &Path) -> Result<()> {
    let copy = || -> std::io::Result<()> {
        let mut source = File::open(from)?;
        let mut target = File::create(to)?;
        let mut buffer = vec![0; CHUNK];
        loop {
            let read = source.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            if buffer[..read].iter().all(|b| *b == 0) {
                target.seek(SeekFrom::Current(read as i64))?;
            } else {
                target.write_all(&buffer[..read])?;
            }
            step();
        }
        let len = target.stream_position()?;
        target.set_len(len)?;
        target.sync_all()
    };
    copy().with_context(|| format!("cannot copy {}", from.display()))
}

/// Copies what `manifest` lists into the empty `to`, then reads it back.
fn copy_tree(from: &Path, to: &Path, manifest: &Manifest, olds: &[&Path]) -> Result<()> {
    let mut expected = manifest.clone();
    for (name, item) in &mut expected {
        step();
        let target = to.join(name);
        match item {
            Item::Dir { .. } => std::fs::create_dir(&target)
                .with_context(|| format!("cannot create {}", target.display()))?,
            Item::File { mode, .. } => {
                copy_file(&from.join(name), &target)?;
                set_mode(&target, *mode)?;
            }
            Item::Link { target: points_at } => {
                let points = retarget(points_at, olds, to);
                symlink(&points, &target)
                    .with_context(|| format!("cannot create {}", target.display()))?;
                *points_at = points.into_os_string().into_vec();
            }
        }
    }
    // Deepest first, so that a read-only parent is closed last.
    for (name, item) in manifest.iter().rev() {
        if let Item::Dir { mode } = item {
            let dir = to.join(name);
            set_mode(&dir, *mode)?;
            File::open(&dir)?.sync_all()?;
        }
    }
    File::open(to)?.sync_all()?;
    step();
    if scan(to)?.0 != expected {
        bail!(
            "the copy at {} differs from {}; nothing was removed",
            to.display(),
            from.display()
        );
    }
    Ok(())
}

/// Removes what an earlier, unfinished move put at the destination.
fn discard_partial(to: &Path, location: Location) -> Result<()> {
    if location == Location::Ledger {
        for name in LEDGER_FILES {
            step();
            remove_if_there(&to.join(name))?;
            remove_if_there(&with_suffix(&to.join("ledger.partial"), &name[14..]))?;
        }
        return Ok(());
    }
    let keep = copying_marker(to, location);
    for entry in std::fs::read_dir(to)? {
        let path = entry?.path();
        if path != keep {
            step();
            remove_entry(&path)?;
        }
    }
    Ok(())
}

fn occupied(to: &Path, location: Location) -> Result<bool> {
    if location == Location::Ledger {
        return Ok(LEDGER_FILES.iter().any(|f| to.join(f).exists()));
    }
    if !to.exists() {
        return Ok(false);
    }
    let mut entries =
        std::fs::read_dir(to).with_context(|| format!("cannot read {}", to.display()))?;
    Ok(entries.any(|e| !e.is_ok_and(|e| is_ours(&e.file_name()))))
}

/// A destination may not be, hold or lie inside the source or another location.
fn refuse_overlap(data: &DataDir, location: Location, from: &Path, to: &Path) -> Result<()> {
    let root = resolve_deep(data.root());
    let ledger = location == Location::Ledger;
    // The data directory itself is where the ledger lives by default.
    if !(ledger && (to == root || from == root))
        && (to.starts_with(from) || from.starts_with(to) || (!ledger && root.starts_with(to)))
    {
        bail!(
            "{} and {} must not contain one another",
            from.display(),
            to.display()
        );
    }
    for other in Location::ALL.into_iter().filter(|o| *o != location) {
        let dir = resolve_deep(data.dir(other));
        if other == Location::Ledger && dir == root {
            continue;
        }
        if ledger && to == root {
            continue;
        }
        if overlaps(to, &dir) {
            bail!(
                "{} must not contain or lie inside the {} location {}",
                to.display(),
                other.name(),
                dir.display()
            );
        }
        if !ledger && dir.starts_with(from) {
            bail!(
                "the {name} location {} lies inside {}; move {name} out of it first",
                dir.display(),
                from.display(),
                name = other.name()
            );
        }
    }
    Ok(())
}

fn ledger_manifest(dir: &Path) -> Result<(Manifest, Vec<File>)> {
    let mut manifest = Manifest::new();
    // Closing any handle on a database drops the process's locks on it, so
    // these stay open for as long as the ledger is held.
    let mut held = Vec::new();
    for name in &LEDGER_FILES[..2] {
        let path = dir.join(name);
        if let Ok(mut file) = File::open(&path) {
            let meta = file.metadata()?;
            let (hash, _) = hash_file(&mut file)?;
            manifest.insert(
                PathBuf::from(name),
                Item::File {
                    mode: meta.mode(),
                    len: meta.len(),
                    hash,
                },
            );
            held.push(file);
        }
    }
    Ok((manifest, held))
}

/// The destination with symlinks resolved; only its last part may be missing.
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

pub fn move_data(root: &Path, location: Location, to: &Path, out: &mut dyn Write) -> Result<()> {
    move_with(root, location, to, free_bytes, out)
}

pub(super) fn move_with(
    root: &Path,
    location: Location,
    to: &Path,
    free: FreeBytes,
    out: &mut dyn Write,
) -> Result<()> {
    let _data = lock(root, FlockOperation::NonBlockingLockExclusive)?;
    let mut data = DataDir::new(root);
    let mut records = load(root)?;
    apply_records(&mut data, &records, |_| false);
    let name = location.name();
    let from = data.dir(location).to_owned();

    // Leftovers of earlier moves; none of them is needed for this one.
    settle_moves(&data, &mut records, out)?;

    let to = resolve(&std::path::absolute(to)?)?;
    let real_from = resolve_deep(&from);
    if real_from == to {
        writeln!(out, "{name} is at {}", from.display())?;
        return Ok(());
    }
    for needed in [Location::Ledger, location] {
        if records.get(needed.name()).is_some_and(|r| r.path.is_some()) {
            if let Some(problem) = unusable(data.dir(needed), needed) {
                bail!(problem);
            }
        }
    }
    refuse_overlap(&data, location, &real_from, &to)?;
    refuse_users(location, &real_from)?;

    let db = data.ledger_db();
    let ledger = if db.exists() {
        Some(quiesce(&db)?)
    } else {
        None
    };

    let (manifest, bytes, held) = match location {
        Location::Ledger => {
            let (manifest, held) = ledger_manifest(&real_from)?;
            let bytes = held
                .iter()
                .try_fold(0, |sum, f| f.metadata().map(|m| sum + m.len()))?;
            (manifest, bytes, held)
        }
        _ if real_from.is_dir() => {
            let (manifest, bytes) = scan(&real_from)?;
            (manifest, bytes, Vec::new())
        }
        _ => (Manifest::new(), 0, Vec::new()),
    };

    // Kept as the default spelling, so that the record can be dropped.
    let default = default_dir(&data, location);
    let to = if resolve_deep(&default) == to {
        default.clone()
    } else {
        to
    };

    let note = from.as_os_str().as_bytes();
    let marked = copying_marker(&to, location);
    let resumed = std::fs::read(&marked).is_ok_and(|n| n == note);
    if !resumed && occupied(&to, location)? {
        bail!("{} is not empty; choose an empty directory", to.display());
    }
    if !to.is_dir() {
        std::fs::create_dir(&to).with_context(|| format!("cannot create {}", to.display()))?;
    }
    sync_parent(&to)?;
    step();
    write_durably(&marked, note)?;
    discard_partial(&to, location)?;

    if let Ok(available) = free(&to) {
        if available < bytes {
            bail!(
                "not enough space at {}: {} MB needed, {} MB free",
                to.display(),
                bytes.div_ceil(1 << 20),
                available >> 20
            );
        }
    }
    match location {
        Location::Ledger => {
            if let Some(source) = &ledger {
                step();
                copy_ledger(source, &to.join("ledger.sqlite3"))?;
            }
        }
        _ => copy_tree(&real_from, &to, &manifest, &[&real_from, &from])?,
    }
    refuse_users(location, &real_from)?;
    step();
    write_durably(&marker(&to, location), b"")?;

    let leftover = if manifest.is_empty() && !real_from.is_dir() {
        None
    } else {
        let (stamp, manifest_file, aside) = unused_move_paths(root, location, &real_from)?;
        let listed: Vec<_> = manifest
            .iter()
            .map(|(path, item)| (path.as_os_str().as_bytes(), item))
            .collect();
        write_durably(
            &root.join(PENDING_MANIFEST),
            &serde_json::to_vec(&(name, stamp))?,
        )?;
        write_durably(&root.join(&manifest_file), &serde_json::to_vec(&listed)?)?;
        Some(Leftover {
            path: real_from.clone(),
            aside,
            manifest: manifest_file,
            link: from.is_symlink().then(|| from.clone()),
            kept: false,
        })
    };

    let record = records.entry(name.to_owned()).or_default();
    record.path = (to != default).then(|| to.clone());
    record.leftovers.extend(leftover);
    if location == Location::Worktrees {
        record.former.retain(|f| *f != to && *f != from);
        record.former.push(from.clone());
        record.repair = true;
    }
    step();
    save(root, &records)?;
    // Committed: from here on the new place is the truth.
    step();
    drop(ledger);
    drop(held);

    data.set(location, to.clone());
    settle_moves(&data, &mut records, out)?;
    writeln!(
        out,
        "moved {name} from {} to {}",
        from.display(),
        to.display()
    )?;
    Ok(())
}

/// Finishes what follows a committed move. Nothing here can undo or block it.
fn settle_moves(data: &DataDir, records: &mut Records, out: &mut dyn Write) -> Result<()> {
    let root = data.root();
    let before = records.clone();
    repair(data, records, out)?;
    for location in Location::ALL {
        let current = data.dir(location);
        step();
        let _ = std::fs::remove_file(copying_marker(current, location));
        if current == default_dir(data, location) {
            let _ = std::fs::remove_file(marker(current, location));
        }
        let Some(record) = records.get_mut(location.name()) else {
            continue;
        };
        let current = resolve_deep(current);
        // The data directory is the ledger's default place, not a claim on
        // everything below it.
        let taken: Vec<PathBuf> = Location::ALL
            .into_iter()
            .map(|l| resolve_deep(data.dir(l)))
            .filter(|dir| *dir != resolve_deep(root))
            .collect();
        let mut waiting = Vec::new();
        for mut leftover in std::mem::take(&mut record.leftovers) {
            match clear(root, location, &current, &taken, &mut leftover) {
                Ok(Cleared::Gone) => {
                    step();
                    remove_if_there(&root.join(&leftover.manifest))?;
                    continue;
                }
                Ok(Cleared::Differs(at)) => writeln!(
                    out,
                    "warning: the old copy of {} differs from what was copied; it was kept at {}",
                    location.name(),
                    at.display()
                )?,
                Ok(Cleared::Busy(who)) => writeln!(
                    out,
                    "warning: the old copy of {} at {} is in use by {who}; move again later to remove it",
                    location.name(),
                    leftover.path.display()
                )?,
                Err(e) => writeln!(
                    out,
                    "warning: the old copy of {} at {} was not removed: {e:#}",
                    location.name(),
                    leftover.path.display()
                )?,
            }
            waiting.push(leftover);
        }
        record.leftovers = waiting;
    }
    records.retain(|_, r| {
        r.path.is_some() || !r.leftovers.is_empty() || !r.former.is_empty() || r.repair
    });
    if *records != before {
        step();
        save(root, records)?;
    }
    recover_manifest(root, records)
}

fn manifest_name(location: Location, stamp: u128) -> String {
    format!("moved-{}-{stamp}.json", location.name())
}

/// Choose names that do not already belong to another move or an owner file.
fn unused_move_paths(
    root: &Path,
    location: Location,
    source: &Path,
) -> Result<(u128, String, PathBuf)> {
    let mut stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    loop {
        let name = manifest_name(location, stamp);
        let manifest = root.join(&name);
        let aside = if location == Location::Ledger {
            source.join(format!("ledger.sqlite3.moved-{stamp}"))
        } else {
            with_suffix(source, &format!(".pizza-old-{stamp}"))
        };
        let mut candidates = vec![manifest.with_extension("partial"), manifest, aside.clone()];
        if location == Location::Ledger {
            candidates.extend([with_suffix(&aside, "-wal"), with_suffix(&aside, "-shm")]);
        }
        let mut occupied = false;
        for path in candidates {
            match std::fs::symlink_metadata(path) {
                Ok(_) => occupied = true,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
        }
        if !occupied {
            return Ok((stamp, name, aside));
        }
        stamp += 1;
    }
}

/// Only the pending journal can identify an unreferenced manifest as ours.
fn recover_manifest(root: &Path, records: &Records) -> Result<()> {
    let journal = root.join(PENDING_MANIFEST);
    match std::fs::read(&journal) {
        Ok(bytes) => {
            let (name, stamp): (String, u128) = serde_json::from_slice(&bytes)?;
            let location = Location::parse(&name).context("invalid pending move location")?;
            let name = manifest_name(location, stamp);
            let manifest = root.join(&name);
            let used = records.values().any(|record| {
                record
                    .leftovers
                    .iter()
                    .any(|leftover| leftover.manifest == name)
            });
            step();
            remove_if_there(&manifest.with_extension("partial"))?;
            if !used {
                remove_if_there(&manifest)?;
            }
            sync_parent(&journal)?;
            step();
            remove_if_there(&journal)?;
            sync_parent(&journal)?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    remove_if_there(&journal.with_extension("partial"))?;
    remove_if_there(&root.join(RECORDS).with_extension("partial"))
}

/// Points git at worktrees that were moved.
pub(super) fn repair(data: &DataDir, records: &mut Records, out: &mut dyn Write) -> Result<()> {
    let Some(record) = records.get_mut(Location::Worktrees.name()) else {
        return Ok(());
    };
    let dir = data.dir(Location::Worktrees);
    if record.repair && dir.is_dir() {
        step();
        match repair_worktrees(dir, out) {
            Ok(()) => record.repair = false,
            Err(e) => writeln!(out, "warning: {e:#}")?,
        }
    }
    Ok(())
}

enum Cleared {
    Gone,
    Differs(PathBuf),
    Busy(String),
}

/// Removes one old copy, unless something in it is not what was copied.
fn clear(
    root: &Path,
    location: Location,
    current: &Path,
    taken: &[PathBuf],
    leftover: &mut Leftover,
) -> Result<Cleared> {
    let ledger = location == Location::Ledger;
    if leftover.kept {
        let there = if ledger {
            ["", "-wal", "-shm"]
                .iter()
                .any(|suffix| with_suffix(&leftover.aside, suffix).exists())
        } else {
            leftover.aside.exists() || leftover.path.exists()
        };
        return Ok(if there {
            Cleared::Differs(kept_at(leftover))
        } else {
            Cleared::Gone
        });
    }
    if let Some(link) = &leftover.link {
        if link.is_symlink() && resolve_deep(link) != current {
            step();
            remove_if_there(link)?;
        }
    }
    // Never touch what is in use as a location now.
    let in_use = if ledger {
        leftover.path == current
    } else {
        !leftover.aside.exists() && taken.iter().any(|dir| overlaps(&leftover.path, dir))
    };
    if in_use {
        return Ok(Cleared::Gone);
    }
    let bytes = match std::fs::read(root.join(&leftover.manifest)) {
        Ok(bytes) => bytes,
        // Already cleared; only the record was not updated.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Cleared::Gone),
        Err(e) => return Err(e.into()),
    };
    let listed: Vec<(Vec<u8>, Item)> = serde_json::from_slice(&bytes)?;
    let copied: Manifest = listed
        .into_iter()
        .map(|(path, item)| (PathBuf::from(std::ffi::OsString::from_vec(path)), item))
        .collect();
    if ledger {
        return clear_ledger(&copied, leftover);
    }

    if !leftover.aside.exists() && leftover.path.is_dir() {
        step();
        // A mount point cannot be renamed; it is then cleared where it is.
        let _ = std::fs::rename(&leftover.path, &leftover.aside);
    }
    let dir = if leftover.aside.exists() {
        leftover.aside.clone()
    } else {
        leftover.path.clone()
    };
    if !dir.is_dir() {
        return Ok(Cleared::Gone);
    }
    let who = users(|path| path.starts_with(&dir));
    if !who.is_empty() {
        return Ok(Cleared::Busy(who.join(", ")));
    }
    // What is already deleted is fine; anything new or changed is not.
    let unchanged = scan(&dir).is_ok_and(|(found, _)| {
        found
            .iter()
            .all(|(path, item)| match (copied.get(path), item) {
                (Some(Item::Dir { .. }), Item::Dir { .. }) => true,
                (Some(was), now) => was == now,
                (None, _) => false,
            })
    });
    if !unchanged {
        leftover.kept = true;
        return Ok(Cleared::Differs(dir));
    }
    set_mode(&dir, std::fs::metadata(&dir)?.mode() | 0o700)?;
    for entry in std::fs::read_dir(&dir)? {
        step();
        remove_entry(&entry?.path())?;
    }
    step();
    // Fails for a mount point, which stays behind empty.
    let _ = std::fs::remove_dir(&dir);
    Ok(Cleared::Gone)
}

fn kept_at(leftover: &Leftover) -> PathBuf {
    if leftover.aside.exists() {
        leftover.aside.clone()
    } else {
        leftover.path.clone()
    }
}

/// The ledger's files share their directory with other data, so they are
/// renamed one by one and never opened as a database.
fn clear_ledger(copied: &Manifest, leftover: &mut Leftover) -> Result<Cleared> {
    let suffixes = ["", "-wal", "-shm"];
    for (name, suffix) in LEDGER_FILES.iter().zip(suffixes) {
        let old = leftover.path.join(name);
        let aside = with_suffix(&leftover.aside, suffix);
        if old.exists() && !aside.exists() {
            step();
            std::fs::rename(&old, &aside)?;
        }
    }
    for (name, suffix) in LEDGER_FILES[..2].iter().zip(suffixes) {
        let aside = with_suffix(&leftover.aside, suffix);
        if !aside.exists() {
            continue;
        }
        let (found, _) = file_item(&aside)?;
        let empty = matches!(found, Item::File { len: 0, .. });
        if copied.get(Path::new(name)) != Some(&found) && !(suffix == "-wal" && empty) {
            leftover.kept = true;
            return Ok(Cleared::Differs(leftover.aside.clone()));
        }
    }
    // The database last: while it is there, the rest is still checked.
    for suffix in ["-shm", "-wal", ""] {
        step();
        remove_if_there(&with_suffix(&leftover.aside, suffix))?;
    }
    step();
    let _ = std::fs::remove_file(leftover.path.join(".pizza-delivery-ledger"));
    // Only succeeds when nothing else is left in it.
    step();
    let _ = std::fs::remove_dir(&leftover.path);
    Ok(Cleared::Gone)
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
pub(super) fn digest(conn: &Connection) -> Result<Vec<u8>> {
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
    step();
    same_ledger(source, &partial)?;
    File::open(&partial)?.sync_all()?;
    step();
    std::fs::rename(&partial, to)?;
    step();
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
    step();
    set_mode(path, meta.permissions().mode() | 0o700)?;
    for entry in std::fs::read_dir(path)? {
        remove_entry(&entry?.path())?;
    }
    std::fs::remove_dir(path).with_context(|| format!("cannot remove {}", path.display()))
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

#[cfg(test)]
#[allow(clippy::panic)]
pub(super) mod kill {
    use std::cell::Cell;

    thread_local! {
        static LEFT: Cell<Option<usize>> = const { Cell::new(None) };
    }

    /// Panics at the step after the next `steps` ones; `None` never does.
    pub fn after(steps: Option<usize>) {
        LEFT.with(|left| left.set(steps));
    }

    pub fn step() {
        LEFT.with(|left| match left.get() {
            Some(0) => {
                left.set(None);
                panic!("killed");
            }
            Some(n) => left.set(Some(n - 1)),
            None => {}
        });
    }
}
