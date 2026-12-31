pub mod stream;

use super::{model_flag, strings, AgentDefinition, Limits, Models, SandboxNeeds, UsageSupport};
use crate::classify::{
    client_error, mentions_quota, overloaded, Classified, Failure, Observation, RawRun,
};
use crate::quota::QuotaStatus;
use crate::routing::{Capability, CHECKED_STAGES};
use stream::{parse_stream, AgentRun, Outcome};

fn command(prompt: &str, model: Option<&str>) -> Vec<String> {
    [
        strings(&["-p", prompt, "--output-format", "stream-json", "--verbose"]),
        model_flag("--model", model),
    ]
    .concat()
}

/// Job model aliases the built-in `claude` agent maps to its own models.
pub(crate) const TIER_ALIASES: [(&str, &str); 3] =
    [("fast", "haiku"), ("balanced", "sonnet"), ("deep", "opus")];

/// The model Claude runs a stage on when neither the job nor the routing rule
/// names one. Without this the CLI falls back to the owner's own default,
/// which can be Opus. Opus is never chosen here: it needs an explicit pick.
pub fn default_model(stage: &str) -> &'static str {
    match stage {
        "triage" | "memorize" => "haiku",
        _ => "sonnet",
    }
}

fn claude_failure(run: &AgentRun, exit_code: Option<i32>, raw_text: &str) -> Option<Failure> {
    let rejected = run.rate_limit.as_ref().filter(|r| !r.allowed);
    let quota = |reason: String| Failure::QuotaExhausted {
        resets_at_ms: run.rate_limit.as_ref().and_then(|r| r.resets_at_ms),
        reason,
    };
    match &run.outcome {
        Outcome::Succeeded => None,
        Outcome::Failed {
            reason,
            retryable: true,
        } => Some(if rejected.is_some() || mentions_quota(raw_text) {
            quota(reason.clone())
        } else {
            Failure::Transient(match exit_code {
                Some(code) => format!("{reason} (exit {code})"),
                None => reason.clone(),
            })
        }),
        Outcome::Failed { reason, .. } => {
            let status = run.api_error_status;
            let text = run.result_text.as_deref().unwrap_or_default();
            // The provider's own message says why (for example which model
            // was unknown); the status alone does not.
            let detail = text
                .lines()
                .find(|l| !l.trim().is_empty())
                .unwrap_or_default();
            let detailed = if detail.is_empty() {
                reason.clone()
            } else {
                format!("{reason}: {}", detail.chars().take(200).collect::<String>())
            };
            Some(if status == Some(429) {
                quota(reason.clone())
            } else if status.is_some_and(client_error) {
                // A refused call never parks the job as quota, whatever the
                // body says or whichever window is exhausted.
                Failure::ProviderError(detailed)
            } else if rejected.is_some() || mentions_quota(text) || mentions_quota(reason) {
                quota(reason.clone())
            } else if status.is_some_and(overloaded) {
                Failure::Transient(detailed)
            } else {
                Failure::ProviderError(detailed)
            })
        }
    }
}

fn classify(run: &RawRun<'_>, required_skill: Option<&str>) -> Classified {
    let parsed = parse_stream(run.stdout);
    let observation = parsed.rate_limit.as_ref().map(|r| Observation {
        status: if r.allowed {
            QuotaStatus::Allowed
        } else {
            QuotaStatus::Exhausted
        },
        utilization_permille: r.utilization_permille,
        resets_at_ms: r.resets_at_ms,
    });
    let missing_skill = required_skill.filter(|skill| {
        !parsed.slash_commands.is_empty() && !parsed.slash_commands.iter().any(|s| s == skill)
    });
    let failure = if let Some(skill) = missing_skill {
        Some(Failure::Config(format!("skill '{skill}' is not installed")))
    } else if run.timed_out {
        Some(Failure::Timeout)
    } else {
        claude_failure(
            &parsed,
            run.exit_code,
            &format!("{}\n{}", run.stdout, run.stderr),
        )
    };
    Classified {
        usage: parsed.usage,
        session_id: parsed.session_id,
        observation,
        failure,
    }
}

pub(super) const DEFINITION: AgentDefinition = AgentDefinition {
    name: "claude",
    capabilities: &[
        Capability::Skills,
        Capability::Resume,
        Capability::Subagents,
        Capability::StructuredQuota,
    ],
    command,
    usage: UsageSupport::Parsed,
    mcp_config_flag: Some("--mcp-config"),
    classify,
    models: Models {
        list_args: None,
        recognizes: crate::triage::is_claude_model,
        stage_default: |stage| Some(default_model(stage)),
        takes_decider_pick: true,
    },
    triage_hint: "Ambiguous or risky work, and any stage that needs subagents or MCP tools.",
    suitable_stages: &CHECKED_STAGES,
    limits: Limits {
        spend_cap_flag: Some("--max-budget-usd"),
        refused_stages: &[],
    },
    sandbox: SandboxNeeds {
        state_paths: &[".claude", ".claude.json"],
        hosts: &["api.anthropic.com"],
    },
};
