use super::{
    model_flag, reactive, strings, AgentDefinition, Limits, Models, SandboxNeeds, UsageSupport,
};
use crate::classify::{Classified, RawRun};
use crate::routing::Capability;

fn command(prompt: &str, model: Option<&str>) -> Vec<String> {
    [
        strings(&["chat", "-q", prompt, "-Q", "--format", "stream-json"]),
        model_flag("--model", model),
    ]
    .concat()
}

fn classify(run: &RawRun<'_>, _required_skill: Option<&str>) -> Classified {
    reactive::classify(
        &reactive::Rules {
            credential_failures_are_config: true,
            quota_wording: false,
            provider_failed: |_| true,
        },
        run,
    )
}

pub(super) const DEFINITION: AgentDefinition = AgentDefinition {
    name: "hermes",
    capabilities: &[Capability::Resume],
    command,
    usage: UsageSupport::Unknown,
    mcp_config_flag: None,
    classify,
    models: Models {
        list_args: None,
        recognizes: |_| false,
        stage_default: |_| None,
        takes_decider_pick: false,
    },
    triage_hint: "Cheap stages that need no skills.",
    suitable_stages: &["triage", "memorize"],
    limits: Limits {
        spend_cap_flag: None,
        refused_stages: &[],
    },
    sandbox: SandboxNeeds {
        state_paths: &[".hermes"],
        hosts: &[],
    },
};
