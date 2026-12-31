//! One job through the whole factory: the real binary, fake agents, a bare git
//! remote and a fake `gh` that really merges into that remote.
//!
//! A new case is a `Scenario` with the fields that differ from the default.

use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use super::{Harness, LedgerRow, TestResult, VALID_HANDOFF_AGENT};

/// What differs between end-to-end cases.
pub struct Scenario {
    pub prompt: &'static str,
    pub base_files: &'static [(&'static str, &'static str)],
    pub protected_paths: &'static [&'static str],
    /// Shell run by the implementing agent in the job's worktree.
    pub implement: &'static str,
    /// Extra environment for the daemon.
    pub env: &'static [(&'static str, &'static str)],
    /// Conclusion of the pull request's only CI check.
    pub ci: &'static str,
}

impl Default for Scenario {
    fn default() -> Self {
        Self {
            prompt: "add a greeting file",
            base_files: &[],
            protected_paths: &[],
            implement: "echo hello > greeting.txt\n\
                        git add greeting.txt\n\
                        git -c user.name=agent -c user.email=a@a commit -q -m 'add greeting'",
            env: &[],
            ci: "SUCCESS",
        }
    }
}

/// A finished job and everything it left outside the daemon.
pub struct Run {
    pub harness: Harness,
    pub job: String,
    pub state: String,
    pub events: Vec<LedgerRow>,
    remote: PathBuf,
    gh_log: PathBuf,
}

impl Scenario {
    /// Submits the job and follows it until it ends.
    pub fn run(self) -> TestResult<Run> {
        let script = format!(
            "#!/bin/sh\ncase \"$PIZZA_DELIVERY_HANDOFF\" in\n*-implement/*)\n{}\n;;\nesac\n{}",
            self.implement,
            VALID_HANDOFF_AGENT.trim_start_matches("#!/bin/sh\n"),
        );
        let mut harness = Harness::with_agent(&script)?;
        for (key, value) in self.env {
            harness = harness.with_env(key, value);
        }
        let repo = harness.repo()?;
        if !self.protected_paths.is_empty() {
            let data = harness.data_dir();
            fs::create_dir_all(&data)?;
            fs::write(
                data.join("trust.json"),
                serde_json::json!({
                    "repos": { repo.to_string_lossy(): { "protected_paths": self.protected_paths } }
                })
                .to_string(),
            )?;
        }
        if !self.base_files.is_empty() {
            for (name, contents) in self.base_files {
                let path = repo.join(name);
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(path, contents)?;
                harness.vcs(&repo, &["add", "--", name])?;
            }
            harness.vcs(&repo, &["commit", "-qm", "Add base files"])?;
        }
        harness.vcs(&repo, &["push", "-q", "origin", "main"])?;
        let remote = PathBuf::from(harness.vcs(&repo, &["remote", "get-url", "origin"])?);
        let gh_log = harness.root().join("gh-calls");
        install_gh(harness.root(), &remote, &gh_log, self.ci)?;

        let job = harness.submit_in_repo(self.prompt)?;
        let ended =
            harness.wait_for_state(&job, &["completed", "failed", "cancelled", "needs-human"])?;
        let state = ended["state"].as_str().unwrap_or_default().to_owned();
        // The daemon may still be writing after the state turns final, so the
        // job's story stops at the event that ended it.
        let mut events = Vec::new();
        for row in harness.ledger()?.into_iter().filter(|r| r.job_id == job) {
            let last = matches!(
                row.kind.as_str(),
                "job-completed" | "job-failed" | "job-cancelled" | "job-needs-human"
            );
            events.push(row);
            if last {
                break;
            }
        }
        Ok(Run {
            harness,
            job,
            state,
            events,
            remote,
            gh_log,
        })
    }
}

impl Run {
    /// Event kinds in ledger order, without `lease-released`: a worker writes
    /// it after its stage succeeded, when another worker may already have
    /// claimed the next one, so its place in the ledger varies.
    pub fn kinds(&self) -> Vec<&str> {
        self.events
            .iter()
            .map(|e| e.kind.as_str())
            .filter(|kind| *kind != "lease-released")
            .collect()
    }

    /// The names of the stages the job ran, in order.
    pub fn stages(&self) -> Vec<&str> {
        self.events
            .iter()
            .filter(|e| e.kind == "stage-planned")
            .filter_map(|e| e.payload["name"].as_str())
            .collect()
    }

    /// The first event of a kind.
    pub fn event(&self, kind: &str) -> TestResult<&LedgerRow> {
        self.events
            .iter()
            .find(|e| e.kind == kind)
            .ok_or_else(|| format!("no {kind} event in {:?}", self.kinds()).into())
    }

    /// Runs git in the bare remote, i.e. on what the host received.
    pub fn remote_git(&self, args: &[&str]) -> TestResult<String> {
        self.harness.vcs(&self.remote, args)
    }

    /// The `gh` subcommands the daemon ran, such as `pr merge`, in order.
    pub fn gh_calls(&self) -> TestResult<Vec<String>> {
        let log = match fs::read_to_string(&self.gh_log) {
            Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
            read => read?,
        };
        Ok(log.lines().map(str::to_owned).collect())
    }
}

/// Writes a `gh` that knows one PR: the branch it was created from, with one CI
/// check that ends in `ci` and passes on the base branch. It refuses to merge a draft and any subcommand it does not fake.
fn install_gh(root: &Path, remote: &Path, log: &Path, ci: &str) -> TestResult {
    let script = format!(
        r#"#!/bin/sh
set -e
echo "$1 $2" >> '{log}'
remote='{remote}'
case "$1 $2" in
"label create") ;;
"pr create")
    if [ -f '{root}/pr-head' ]; then
        printf 'a pull request for this branch already exists:\nhttps://github.com/o/r/pull/1\n' >&2
        exit 1
    fi
    git symbolic-ref --short HEAD > '{root}/pr-head'
    echo https://github.com/o/r/pull/1 ;;
"pr view")
    case "$*" in
    *baseRefName*) echo main ;;
    *) echo '{{"mergeable":"MERGEABLE","mergeStateStatus":"CLEAN","statusCheckRollup":[{{"name":"ci","status":"COMPLETED","conclusion":"{ci}"}}]}}' ;;
    esac ;;
"pr checks") [ {ci} = SUCCESS ] || echo ci ;;
"api "*|"run list") ;;
"pr ready") : > '{root}/pr-ready' ;;
"pr merge")
    [ -f '{root}/pr-ready' ] || {{ echo "pull request is a draft" >&2; exit 1; }}
    head=$(cat '{root}/pr-head')
    tree=$(git -C "$remote" merge-tree --write-tree main "$head")
    merge=$(git -C "$remote" -c user.name=gh -c user.email=gh@gh \
        commit-tree "$tree" -p main -p "$head" -m "Merge pull request #1")
    git -C "$remote" update-ref refs/heads/main "$merge" ;;
*) echo "fake gh: unsupported: $*" >&2; exit 1 ;;
esac
"#,
        log = log.display(),
        remote = remote.display(),
        root = root.display(),
    );
    let bin = root.join("bin");
    fs::create_dir_all(&bin)?;
    fs::write(bin.join("gh"), script)?;
    fs::set_permissions(bin.join("gh"), fs::Permissions::from_mode(0o755))?;
    Ok(())
}
