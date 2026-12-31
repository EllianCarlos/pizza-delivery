use super::{model_flag, reactive, strings, AgentDefinition, Limits, Models, SandboxNeeds};
use crate::classify::{Classified, RawRun};
use crate::routing::Capability;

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

fn classify(run: &RawRun<'_>, _required_skill: Option<&str>) -> Classified {
    reactive::classify(
        &reactive::Rules {
            credential_failures_are_config: true,
            quota_wording: true,
            provider_failed: |_| true,
        },
        run,
    )
}

pub(super) const DEFINITION: AgentDefinition = AgentDefinition {
    name: "agy",
    capabilities: &[Capability::Skills],
    command,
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
