//! Where the daemon keeps its data. Ledger events record paths relative to the
//! data directory (`jobs/...`, `worktrees/...`); [`DataDir`] maps them to
//! wherever each kind of data lives now, so old records survive a move.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Location {
    Ledger,
    Artifacts,
    Logs,
    Metrics,
    Worktrees,
}

impl Location {
    pub const ALL: [Self; 5] = [
        Self::Ledger,
        Self::Artifacts,
        Self::Logs,
        Self::Metrics,
        Self::Worktrees,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Ledger => "ledger",
            Self::Artifacts => "artifacts",
            Self::Logs => "logs",
            Self::Metrics => "metrics",
            Self::Worktrees => "worktrees",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.name() == name)
    }

    /// The first component of the recorded paths held here. The ledger holds
    /// no recorded paths.
    fn prefix(self) -> Option<&'static str> {
        match self {
            Self::Ledger => None,
            Self::Artifacts => Some("jobs"),
            Self::Logs => Some("logs"),
            Self::Metrics => Some("metrics"),
            Self::Worktrees => Some("worktrees"),
        }
    }

    pub fn env_key(self) -> &'static str {
        match self {
            Self::Ledger => "PIZZA_DELIVERY_LEDGER_DIR",
            Self::Artifacts => "PIZZA_DELIVERY_ARTIFACTS_DIR",
            Self::Logs => "PIZZA_DELIVERY_LOGS_DIR",
            Self::Metrics => "PIZZA_DELIVERY_METRICS_DIR",
            Self::Worktrees => "PIZZA_DELIVERY_WORKTREES_DIR",
        }
    }
}

/// The data directory and the directory of each kind of data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataDir {
    root: PathBuf,
    dirs: [PathBuf; 5],
    former_worktrees: Vec<PathBuf>,
}

impl DataDir {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let dirs = Location::ALL.map(|l| match l.prefix() {
            Some(prefix) => root.join(prefix),
            None => root.clone(),
        });
        Self {
            root,
            dirs,
            former_worktrees: Vec::new(),
        }
    }

    pub fn set_former_worktrees(&mut self, former: Vec<PathBuf>) {
        self.former_worktrees = former;
    }

    /// Where a repository recorded at `path` is now: one that lay below an
    /// earlier worktrees location moved with it.
    pub fn current(&self, path: impl AsRef<Path>) -> PathBuf {
        let path = path.as_ref();
        let worktrees = self.dir(Location::Worktrees);
        if !path.starts_with(worktrees) {
            for former in &self.former_worktrees {
                if let Ok(rest) = path.strip_prefix(former) {
                    return worktrees.join(rest);
                }
            }
        }
        path.to_owned()
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn dir(&self, location: Location) -> &Path {
        &self.dirs[location as usize]
    }

    pub fn set(&mut self, location: Location, dir: impl Into<PathBuf>) {
        self.dirs[location as usize] = dir.into();
    }

    pub fn ledger_db(&self) -> PathBuf {
        self.dir(Location::Ledger).join("ledger.sqlite3")
    }

    /// The file a recorded path names. Absolute paths are returned unchanged.
    pub fn join(&self, recorded: impl AsRef<Path>) -> PathBuf {
        let recorded = recorded.as_ref();
        for location in Location::ALL {
            if let Some(rest) = location
                .prefix()
                .and_then(|prefix| recorded.strip_prefix(prefix).ok())
            {
                let dir = self.dir(location);
                return if rest.as_os_str().is_empty() {
                    dir.to_owned()
                } else {
                    dir.join(rest)
                };
            }
        }
        self.root.join(recorded)
    }

    /// The path to record for a file: the inverse of [`DataDir::join`].
    /// Paths outside every location are returned unchanged.
    pub fn recorded(&self, file: &Path) -> PathBuf {
        for location in Location::ALL {
            if let Some(prefix) = location.prefix() {
                if let Ok(rest) = file.strip_prefix(self.dir(location)) {
                    return Path::new(prefix).join(rest);
                }
            }
        }
        file.strip_prefix(&self.root).unwrap_or(file).to_owned()
    }
}

impl AsRef<Path> for DataDir {
    fn as_ref(&self) -> &Path {
        &self.root
    }
}

impl From<PathBuf> for DataDir {
    fn from(root: PathBuf) -> Self {
        Self::new(root)
    }
}

/// Free-space limits in bytes; 0 turns a limit off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpaceLimits {
    pub warn: u64,
    pub stop: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Space {
    Enough,
    Low,
    TooLow,
}

pub fn space(free: u64, limits: SpaceLimits) -> Space {
    if free < limits.stop {
        Space::TooLow
    } else if free < limits.warn {
        Space::Low
    } else {
        Space::Enough
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorded_paths_follow_their_location() {
        let mut data = DataDir::new("/d");
        assert_eq!(data.join("jobs/a/x.md"), PathBuf::from("/d/jobs/a/x.md"));
        data.set(Location::Artifacts, "/big/artifacts");
        data.set(Location::Worktrees, "/big/trees");

        assert_eq!(
            data.join("jobs/a/x.md"),
            PathBuf::from("/big/artifacts/a/x.md")
        );
        assert_eq!(data.join("worktrees/r/j"), PathBuf::from("/big/trees/r/j"));
        assert_eq!(data.join("trust.json"), PathBuf::from("/d/trust.json"));
        assert_eq!(
            data.recorded(Path::new("/big/trees/r/j/spec.md")),
            PathBuf::from("worktrees/r/j/spec.md")
        );
        assert_eq!(
            data.recorded(Path::new("jobs/a/x.md")),
            PathBuf::from("jobs/a/x.md")
        );
    }

    #[test]
    fn free_space_warns_before_it_stops() {
        let limits = SpaceLimits { warn: 10, stop: 5 };
        assert_eq!(space(10, limits), Space::Enough);
        assert_eq!(space(9, limits), Space::Low);
        assert_eq!(space(4, limits), Space::TooLow);
        assert_eq!(space(0, SpaceLimits { warn: 0, stop: 0 }), Space::Enough);
    }
}
