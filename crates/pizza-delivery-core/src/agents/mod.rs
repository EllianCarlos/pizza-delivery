//! The port between the core and the agent CLIs: one [`AgentDefinition`] per
//! agent, one module each. Code elsewhere asks the definition and never
//! matches on [`AdapterKind`]. See `docs/adding-an-agent.md`.

use serde::{Deserialize, Serialize};

use crate::classify::{Classified, RawRun};
use crate::routing::Capability;

mod agy;
pub mod claude;
mod hermes;
mod opencode;
mod reactive;

#[cfg(test)]
mod contract;
#[cfg(test)]
mod usage_tests;

/// Declares [`AdapterKind`] from the list of definition modules, so a variant
/// cannot exist without a definition or be left out of [`AdapterKind::ALL`].
macro_rules! agents {
    ($($variant:ident => $module:ident),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum AdapterKind {
            $($variant),+
        }

        impl AdapterKind {
            pub const ALL: &'static [AdapterKind] = &[$(AdapterKind::$variant),+];

            pub fn definition(self) -> &'static AgentDefinition {
                match self {
                    $(AdapterKind::$variant => &$module::DEFINITION),+
                }
            }
        }
    };
}

agents! {
    Claude => claude,
    Opencode => opencode,
    Hermes => hermes,
    Agy => agy,
}

impl AdapterKind {
    pub fn capabilities(self) -> &'static [Capability] {
        self.definition().capabilities
    }

    pub fn has(self, needed: &[Capability]) -> bool {
        needed.iter().all(|c| self.capabilities().contains(c))
    }
}

/// Everything the daemon needs to know about one agent CLI. Every field is
/// required, so an incomplete definition does not compile.
pub struct AgentDefinition {
    /// The `adapter` value in the routing file.
    pub name: &'static str,
    pub capabilities: &'static [Capability],
    /// Arguments that run one prompt headless, on `model` when given.
    pub command: fn(prompt: &str, model: Option<&str>) -> Vec<String>,
    /// Whether `classify` reads token counts from this CLI's output.
    pub usage: UsageSupport,
    /// Flag that hands the CLI an MCP config file, if it takes one.
    pub mcp_config_flag: Option<&'static str>,
    /// Reads a finished run: usage, session id, quota state and errors.
    pub classify: fn(run: &RawRun<'_>, required_skill: Option<&str>) -> Classified,
    pub models: Models,
    /// When triage should choose this agent. Not used yet.
    pub triage_hint: &'static str,
    /// Stages this agent suits. Triage does not read this yet, and the router
    /// does not restrict a chain to it.
    pub suitable_stages: &'static [&'static str],
    pub limits: Limits,
    /// What a sandbox would have to allow. Not applied yet.
    pub sandbox: SandboxNeeds,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageSupport {
    Parsed,
    /// The CLI's output carries no counts we can read: usage stays unknown.
    Unknown,
}

pub struct Models {
    /// Arguments of a cheap, side-effect-free "list models" command.
    pub list_args: Option<&'static [&'static str]>,
    /// Whether a bare job `model` name (not an alias or `agent:model`) is one
    /// this agent runs.
    pub recognizes: fn(name: &str) -> bool,
    /// The model for a stage when nothing names one. None leaves the choice to
    /// the CLI.
    pub stage_default: fn(stage: &str) -> Option<&'static str>,
    /// Whether the model decider's pick applies to this agent.
    pub takes_decider_pick: bool,
}

pub struct Limits {
    /// Flag that makes the CLI enforce a spend cap in USD itself.
    pub spend_cap_flag: Option<&'static str>,
    /// Stages the router never gives this agent.
    pub refused_stages: &'static [&'static str],
}

pub struct SandboxNeeds {
    /// Paths under the home directory the CLI reads and writes.
    pub state_paths: &'static [&'static str],
    /// Hosts the CLI itself calls. Empty when it depends on the provider the
    /// owner configured in the CLI.
    pub hosts: &'static [&'static str],
}

pub struct CommandRequest<'a> {
    pub prompt: &'a str,
    pub model: Option<&'a str>,
    pub max_cost_usd: Option<&'a str>,
    pub mcp_config: Option<&'a str>,
}

impl AgentDefinition {
    /// The full argument list: the command, then the flags this CLI supports
    /// for the spend cap and the MCP config.
    pub fn args(&self, request: &CommandRequest<'_>) -> Vec<String> {
        let mut args = (self.command)(request.prompt, request.model);
        for (flag, value) in [
            (self.limits.spend_cap_flag, request.max_cost_usd),
            (self.mcp_config_flag, request.mcp_config),
        ] {
            if let (Some(flag), Some(value)) = (flag, value) {
                args.extend([flag.to_owned(), value.to_owned()]);
            }
        }
        args
    }
}

fn strings(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| (*s).to_owned()).collect()
}

fn model_flag(flag: &str, model: Option<&str>) -> Vec<String> {
    model.map(|m| strings(&[flag, m])).unwrap_or_default()
}
