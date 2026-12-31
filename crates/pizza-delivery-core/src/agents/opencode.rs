use serde_json::Value;

use super::{model_flag, reactive, strings, AgentDefinition, Limits, Models, SandboxNeeds};
use crate::classify::{Classified, RawRun};
use crate::routing::Capability;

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

fn classify(run: &RawRun<'_>, _required_skill: Option<&str>) -> Classified {
    reactive::classify(
        &reactive::Rules {
            credential_failures_are_config: false,
            quota_wording: true,
            provider_failed: has_error_event,
        },
        run,
    )
}

pub(super) const DEFINITION: AgentDefinition = AgentDefinition {
    name: "opencode",
    // The daemon renders each stage template into one self-contained prompt,
    // so a CLI that takes a prompt argument can follow it.
    capabilities: &[Capability::Skills, Capability::Resume],
    command,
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
