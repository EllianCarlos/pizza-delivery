//! One contract every agent definition must meet, driven by output recorded
//! from the real CLI under `docs/fixtures/<agent name>/`.

use std::fs;
use std::path::PathBuf;

use crate::agents::{AdapterKind, CommandRequest, UsageSupport};
use crate::classify::{classify, Failure, RawRun};
use crate::routing::{stage_capabilities, CHECKED_STAGES};
use crate::usage::{Usage, UsageQuality};

struct Recording {
    case: String,
    stdout: String,
    stderr: String,
    exit_code: Option<i32>,
}

impl Recording {
    fn run(&self) -> RawRun<'_> {
        RawRun {
            exit_code: self.exit_code,
            stdout: &self.stdout,
            stderr: &self.stderr,
            timed_out: false,
        }
    }
}

/// Every `<case>.stdout.*` recorded for the agent, with its stderr and exit
/// code. `*-probe` experiments are read and checked like any other case.
fn recordings(name: &str) -> std::io::Result<Vec<Recording>> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/fixtures")
        .join(name);
    let mut found = Vec::new();
    for entry in fs::read_dir(&dir)? {
        let path = entry?.path();
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let Some((case, _)) = file.split_once(".stdout.") else {
            continue;
        };
        found.push(Recording {
            case: case.to_owned(),
            stdout: fs::read_to_string(&path)?,
            stderr: fs::read_to_string(dir.join(format!("{case}.stderr.txt")))?,
            exit_code: fs::read_to_string(dir.join(format!("{case}.exitcode")))?
                .trim()
                .parse()
                .ok(),
        });
    }
    Ok(found)
}

#[test]
fn every_agent_reads_its_recorded_output() -> std::io::Result<()> {
    for &kind in AdapterKind::ALL {
        let name = kind.definition().name;
        let recorded = recordings(name)?;
        // Both, so that a parser that reads every run the same way fails.
        assert!(
            recorded.iter().any(|r| r.exit_code == Some(0)),
            "{name}: record a successful run in docs/fixtures/{name}/"
        );
        assert!(
            recorded.iter().any(|r| r.exit_code != Some(0)),
            "{name}: record a failed run in docs/fixtures/{name}/"
        );
        for r in &recorded {
            let failed = classify(kind, &r.run(), None).failure.is_some();
            assert_eq!(failed, r.exit_code != Some(0), "{name}/{}", r.case);
        }
    }
    Ok(())
}

#[test]
fn every_agent_shows_its_usage_or_declares_it_unknown() -> std::io::Result<()> {
    for &kind in AdapterKind::ALL {
        let def = kind.definition();
        let name = def.name;
        let mut tokens = 0;
        for r in &recordings(name)? {
            let usage = classify(kind, &r.run(), None).usage;
            let case = format!("{name}/{}", r.case);
            match def.usage {
                UsageSupport::Unknown => {
                    assert_eq!(usage, Usage::default(), "{case}");
                }
                UsageSupport::Parsed if r.exit_code == Some(0) && !r.case.ends_with("probe") => {
                    // opencode's recorded run ends inside its last step, which therefore
                    // reports no counts.
                    let expected = match case.as_str() {
                        "opencode/normal" => UsageQuality::Estimated,
                        _ => UsageQuality::Reported,
                    };
                    assert_eq!(usage.quality, expected, "{case}");
                    let (input, output) = (usage.input_tokens, usage.output_tokens);
                    assert!(input.is_some() && output.is_some(), "{case}: {usage:?}");
                    let parts = [
                        usage.fresh_input_tokens,
                        usage.cache_write_tokens,
                        usage.cache_read_tokens,
                    ];
                    assert_eq!(input, Some(parts.iter().flatten().sum()), "{case}");
                    assert!(usage.reasoning_tokens <= output, "{case}");
                    tokens += input.unwrap_or(0) + output.unwrap_or(0);
                }
                UsageSupport::Parsed => {}
            }
        }
        if def.usage == UsageSupport::Parsed {
            assert!(tokens > 0, "{name}: no recorded run shows any tokens");
        }
    }
    Ok(())
}

#[test]
fn every_agent_reports_timeouts_and_signals_as_failures() {
    for &kind in AdapterKind::ALL {
        let name = kind.definition().name;
        let run = |exit_code, timed_out| RawRun {
            exit_code,
            stdout: "",
            stderr: "",
            timed_out,
        };
        assert_eq!(
            classify(kind, &run(None, true), None).failure,
            Some(Failure::Timeout),
            "{name}"
        );
        assert!(
            classify(kind, &run(None, false), None).failure.is_some(),
            "{name}"
        );
    }
}

#[test]
fn every_agent_command_carries_the_prompt_and_the_chosen_model() {
    for &kind in AdapterKind::ALL {
        let def = kind.definition();
        let args = |model| {
            def.args(&CommandRequest {
                prompt: "the prompt",
                model,
                max_cost_usd: None,
                mcp_config: None,
            })
        };
        let count = |args: &[String], wanted: &str| args.iter().filter(|a| *a == wanted).count();
        assert_eq!(count(&args(None), "the prompt"), 1, "{}", def.name);
        assert_eq!(count(&args(Some("a-model")), "a-model"), 1, "{}", def.name);
        assert_eq!(count(&args(None), "a-model"), 0, "{}", def.name);
    }
}

#[test]
fn every_agent_definition_is_filled_in_and_consistent() {
    let mut names = Vec::new();
    for &kind in AdapterKind::ALL {
        let def = kind.definition();
        let name = def.name;
        assert_eq!(
            serde_json::to_value(kind)
                .ok()
                .as_ref()
                .and_then(|v| v.as_str()),
            Some(name),
            "{name}: the name must be the `adapter` value in the routing file"
        );
        assert!(!names.contains(&name), "{name}: defined twice");
        names.push(name);
        assert!(!def.triage_hint.trim().is_empty(), "{name}: triage hint");
        assert!(!def.suitable_stages.is_empty(), "{name}: suitable stages");
        for stage in def.suitable_stages {
            assert!(CHECKED_STAGES.contains(stage), "{name}: {stage}");
            assert!(kind.has(&stage_capabilities(stage)), "{name}: {stage}");
            assert!(
                !def.limits.refused_stages.contains(stage),
                "{name}: {stage}"
            );
        }
        assert!(!def.sandbox.state_paths.is_empty(), "{name}: sandbox needs");
    }
}
