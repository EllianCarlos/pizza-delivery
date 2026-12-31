use serde_json::Value;

use super::{
    model_flag, reactive, strings, AgentDefinition, Limits, Models, SandboxNeeds, UsageSupport,
};
use crate::classify::{Classified, RawRun};
use crate::routing::Capability;
use crate::usage::{Counts, Usage, UsageQuality};

fn command(prompt: &str, model: Option<&str>) -> Vec<String> {
    [
        strings(&[
            "-p",
            prompt,
            "--output-format",
            "json",
            "--dangerously-skip-permissions",
        ]),
        model_flag("--model", model),
    ]
    .concat()
}

/// `cache_read_tokens` is counted beside `input_tokens` (it is often the
/// larger of the two), `thinking_tokens` is part of `output_tokens`
/// (`total_tokens` is input plus output), and no cache write or cost is given.
fn usage(stdout: &str) -> Usage {
    let Some(counters) = serde_json::from_str::<Value>(stdout.trim())
        .ok()
        .into_iter()
        .chain(
            stdout
                .lines()
                .rev()
                .filter_map(|l| serde_json::from_str(l).ok()),
        )
        .find_map(|v| v.get("usage").cloned())
    else {
        return Usage::default();
    };
    let count = |key: &str| counters.get(key).and_then(Value::as_u64);
    let (Some(fresh), Some(output)) = (count("input_tokens"), count("output_tokens")) else {
        return Usage::default();
    };
    Usage::counted(
        Counts {
            fresh,
            cache_write: None,
            cache_read: count("cache_read_tokens"),
            output,
            reasoning: count("thinking_tokens"),
        },
        UsageQuality::Reported,
    )
}

fn classify(run: &RawRun<'_>, _required_skill: Option<&str>) -> Classified {
    let mut classified = reactive::classify(
        &reactive::Rules {
            credential_failures_are_config: true,
            quota_wording: true,
            provider_failed: |_| true,
        },
        run,
    );
    classified.usage = usage(run.stdout);
    classified
}

pub(super) const DEFINITION: AgentDefinition = AgentDefinition {
    name: "agy",
    capabilities: &[Capability::Skills],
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
    triage_hint: "Gemini models: long reading, implementation and review by a \
                  different model family than Claude.",
    suitable_stages: &["spec", "investigate", "implement", "fix", "review"],
    limits: Limits {
        spend_cap_flag: None,
        // agy wrote no handoff on every earlier attempt at this stage, and the
        // stage is too short to retry there.
        refused_stages: &[crate::disambiguate::STAGE],
    },
    sandbox: SandboxNeeds {
        state_paths: &[".gemini"],
        hosts: &["*.googleapis.com"],
    },
};
