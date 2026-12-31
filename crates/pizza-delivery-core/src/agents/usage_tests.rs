//! How each CLI's counts map onto [`Usage`]. The shapes are the recorded ones;
//! the numbers are made up.

use crate::agents::AdapterKind;
use crate::classify::{classify, RawRun};
use crate::usage::{Usage, UsageQuality};

fn usage(kind: AdapterKind, stdout: &str) -> Usage {
    let run = RawRun {
        exit_code: Some(0),
        stdout,
        stderr: "",
        timed_out: false,
    };
    classify(kind, &run, None).usage
}

fn counts(u: &Usage) -> [Option<u64>; 6] {
    [
        u.fresh_input_tokens,
        u.cache_write_tokens,
        u.cache_read_tokens,
        u.input_tokens,
        u.output_tokens,
        u.reasoning_tokens,
    ]
}

const RESULT_1: &str = r#"{"type":"result","total_cost_usd":0.4,"usage":{"input_tokens":10,"cache_creation_input_tokens":100,"cache_read_input_tokens":1000,"output_tokens":40},"modelUsage":{"big":{"inputTokens":10,"cacheCreationInputTokens":100,"cacheReadInputTokens":1000,"outputTokens":40}}}"#;
const RESULT_2: &str = r#"{"type":"result","total_cost_usd":0.5,"usage":{"input_tokens":0,"cache_creation_input_tokens":0,"cache_read_input_tokens":0,"output_tokens":0},"modelUsage":{"big":{"inputTokens":12,"cacheCreationInputTokens":110,"cacheReadInputTokens":1100,"outputTokens":45},"side":{"inputTokens":1,"cacheCreationInputTokens":2,"cacheReadInputTokens":3,"outputTokens":4}}}"#;

#[test]
fn claude_runs_with_several_results_are_totalled_from_model_usage() {
    let u = usage(AdapterKind::Claude, &format!("{RESULT_1}\n{RESULT_2}\n"));
    assert_eq!(
        counts(&u),
        [Some(13), Some(112), Some(1103), Some(1228), Some(49), None]
    );
    assert_eq!(u.cost_microusd, Some(500_000));
    assert_eq!(u.quality, UsageQuality::Reported);
}

#[test]
fn claude_without_model_usage_adds_up_every_result() {
    let line = r#"{"type":"result","usage":{"input_tokens":1,"cache_read_input_tokens":2,"output_tokens":3}}"#;
    let u = usage(AdapterKind::Claude, &format!("{line}\n{line}\n"));
    assert_eq!(u.input_tokens, Some(6));
    assert_eq!(u.output_tokens, Some(6));
    assert_eq!(u.cost_microusd, None);
}

#[test]
fn claude_cut_off_before_a_result_is_estimated_from_its_messages() {
    let line = r#"{"type":"assistant","message":{"id":"m1","usage":{"input_tokens":5,"output_tokens":7}}}"#;
    let u = usage(AdapterKind::Claude, &format!("{line}\n{line}\n"));
    assert_eq!((u.input_tokens, u.output_tokens), (Some(5), Some(7)));
    assert_eq!(u.quality, UsageQuality::Estimated);
    assert_eq!(u.cost_microusd, None);
}

#[test]
fn agy_counts_cache_reads_beside_input_and_thinking_inside_output() {
    let u = usage(
        AdapterKind::Agy,
        r#"{"conversation_id":"c","usage":{"input_tokens":30,"output_tokens":50,"thinking_tokens":15,"cache_read_tokens":1000,"total_tokens":80}}"#,
    );
    assert_eq!(
        counts(&u),
        [Some(30), None, Some(1000), Some(1030), Some(50), Some(15)]
    );
    assert_eq!(u.cost_microusd, None);
}

#[test]
fn opencode_adds_up_its_steps_with_reasoning_beside_output() {
    let step = r#"{"type":"step_finish","part":{"cost":0.01,"tokens":{"input":10,"output":2,"reasoning":5,"cache":{"read":100,"write":1}}}}"#;
    let u = usage(AdapterKind::Opencode, &format!("{step}\n{step}\n"));
    assert_eq!(
        counts(&u),
        [Some(20), Some(2), Some(200), Some(222), Some(14), Some(10)]
    );
    assert_eq!(u.cost_microusd, Some(20_000));
}

#[test]
fn a_cut_off_opencode_run_is_an_estimate() {
    let start = r#"{"type":"step_start"}"#;
    let finish = |reason: &str| {
        format!(
            r#"{{"type":"step_finish","part":{{"reason":"{reason}","tokens":{{"input":1,"output":1}}}}}}"#
        )
    };
    let quality = |lines: &[&str]| usage(AdapterKind::Opencode, &lines.join("\n")).quality;
    let (calls, stop) = (finish("tool-calls"), finish("stop"));

    assert_eq!(quality(&[start, &calls, start]), UsageQuality::Estimated);
    assert_eq!(quality(&[start, &calls]), UsageQuality::Estimated);
    assert_eq!(
        quality(&[start, &calls, start, &stop]),
        UsageQuality::Reported
    );
}

#[test]
fn opencode_without_a_price_leaves_the_cost_unknown() {
    let step = r#"{"type":"step_finish","part":{"cost":0,"tokens":{"input":1,"output":1,"reasoning":0,"cache":{"read":0,"write":0}}}}"#;
    assert_eq!(usage(AdapterKind::Opencode, step).cost_microusd, None);
}

#[test]
fn output_without_any_counts_is_unknown_not_zero() {
    for &kind in AdapterKind::ALL {
        assert_eq!(
            usage(kind, "nothing to read here"),
            Usage::default(),
            "{kind:?}"
        );
    }
}
