//! Classification for CLIs whose output is not parsed: the exit code and the
//! text say what failed. No usage, session id or quota state is read.

use crate::classify::{mentions_quota, mentions_transient_status, Classified, Failure, RawRun};
use crate::usage::Usage;

pub(super) struct Rules {
    /// Whether a missing credential is reported as a configuration failure.
    pub credential_failures_are_config: bool,
    /// Whether quota wording in the output means the quota is exhausted.
    pub quota_wording: bool,
    /// Whether a failed run is the provider's doing rather than a crash.
    pub provider_failed: fn(stdout: &str) -> bool,
}

fn is_credential_failure(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower.contains("no usable credentials")
        || lower.contains("credentials or agent init failed")
        || lower.contains("environment variable is not set")
}

fn failure(rules: &Rules, run: &RawRun<'_>) -> Option<Failure> {
    if run.timed_out {
        return Some(Failure::Timeout);
    }
    let combined = format!("{}\n{}", run.stdout, run.stderr);
    let first_line = |text: &str| {
        text.lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or_default()
            .chars()
            .take(200)
            .collect::<String>()
    };
    match run.exit_code {
        Some(0) => None,
        None => Some(Failure::Crash("agent terminated by a signal".to_owned())),
        Some(code) => {
            let detail = if run.stderr.trim().is_empty() {
                first_line(run.stdout)
            } else {
                first_line(run.stderr)
            };
            let reason = format!("exit {code}: {detail}");
            if rules.credential_failures_are_config && is_credential_failure(&combined) {
                return Some(Failure::Config(reason));
            }
            if rules.quota_wording && mentions_quota(&combined) {
                return Some(Failure::QuotaExhausted {
                    resets_at_ms: None,
                    reason,
                });
            }
            if mentions_transient_status(&combined) {
                return Some(Failure::Transient(reason));
            }
            Some(if (rules.provider_failed)(run.stdout) {
                Failure::ProviderError(reason)
            } else {
                Failure::Crash(reason)
            })
        }
    }
}

pub(super) fn classify(rules: &Rules, run: &RawRun<'_>) -> Classified {
    Classified {
        usage: Usage::default(),
        session_id: None,
        observation: None,
        failure: failure(rules, run),
    }
}
