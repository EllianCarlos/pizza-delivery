use serde_json::Value;

use super::{
    model_flag, reactive, strings, AgentDefinition, Limits, Models, SandboxNeeds, UsageSupport,
};
use crate::classify::{Classified, RawRun};
use crate::routing::Capability;
use crate::usage::{Counts, Usage, UsageQuality};

fn command(prompt: &str, model: Option<&str>) -> Vec<String> {
    [
        strings(&["run", "--format", "json"]),
        model_flag("-m", model),
        strings(&[prompt]),
    ]
    .concat()
}

fn has_error_event(stdout: &str) -> bool {
    stdout
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .any(|v| v.get("type").and_then(Value::as_str) == Some("error"))
}

/// Every `step_finish` carries the tokens of that step alone, so they add up.
/// Reasoning and both cache counts stand beside `input` and `output`. A cost of
/// zero is what opencode writes for a model it has no price for: unknown.
/// A run cut off before its closing step only adds up to an estimate.
fn usage(stdout: &str) -> Usage {
    let mut counts = Counts::default();
    let mut cost = 0.0;
    let mut steps = 0;
    for part in stdout
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v.get("type").and_then(Value::as_str) == Some("step_finish"))
        .filter_map(|v| v.get("part").cloned())
    {
        let Some(tokens) = part.get("tokens") else {
            continue;
        };
        let count = |pointer: &str| tokens.pointer(pointer).and_then(Value::as_u64);
        let add = |total: Option<u64>, n: Option<u64>| n.map(|n| total.unwrap_or(0) + n).or(total);
        let reasoning = count("/reasoning");
        counts.fresh += count("/input").unwrap_or(0);
        counts.output += count("/output").unwrap_or(0) + reasoning.unwrap_or(0);
        counts.reasoning = add(counts.reasoning, reasoning);
        counts.cache_read = add(counts.cache_read, count("/cache/read"));
        counts.cache_write = add(counts.cache_write, count("/cache/write"));
        cost += part.get("cost").and_then(Value::as_f64).unwrap_or(0.0);
        steps += 1;
    }
    if steps == 0 {
        return Usage::default();
    }
    let quality = if cut_off(stdout) {
        UsageQuality::Estimated
    } else {
        UsageQuality::Reported
    };
    let mut usage = Usage::counted(counts, quality);
    usage.cost_microusd = (cost > 0.0).then(|| (cost * 1_000_000.0).round() as u64);
    usage
}

/// Whether the last step was still open, or closed only to call tools, after
/// which opencode always starts another.
fn cut_off(stdout: &str) -> bool {
    stdout
        .lines()
        .rev()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find_map(|v| match v.get("type").and_then(Value::as_str) {
            Some("step_start") => Some(true),
            Some("step_finish") => {
                Some(v.pointer("/part/reason").and_then(Value::as_str) == Some("tool-calls"))
            }
            _ => None,
        })
        .unwrap_or(false)
}

fn classify(run: &RawRun<'_>, _required_skill: Option<&str>) -> Classified {
    let mut classified = reactive::classify(
        &reactive::Rules {
            credential_failures_are_config: false,
            quota_wording: true,
            provider_failed: has_error_event,
        },
        run,
    );
    classified.usage = usage(run.stdout);
    classified
}

pub(super) const DEFINITION: AgentDefinition = AgentDefinition {
    name: "opencode",
    // The daemon renders each stage template into one self-contained prompt,
    // so a CLI that takes a prompt argument can follow it.
    capabilities: &[Capability::Skills, Capability::Resume],
    command,
    usage: UsageSupport::Parsed,
    mcp_config_flag: None,
    classify,
    models: Models {
        list_args: Some(&["models"]),
        recognizes: |_| false,
        stage_default: |_| None,
        takes_decider_pick: false,
    },
    triage_hint: "Models from other providers, including free ones: well-specified \
                  changes and second opinions.",
    suitable_stages: &["investigate", "act", "implement", "fix", "review"],
    limits: Limits {
        spend_cap_flag: None,
        refused_stages: &[],
    },
    sandbox: SandboxNeeds {
        state_paths: &[".config/opencode", ".local/share/opencode"],
        hosts: &[],
    },
};
