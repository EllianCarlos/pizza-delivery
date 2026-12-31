//! Corrects usage that was recorded wrong or not at all, from the saved output
//! of the run. History is append-only: the correction is a new
//! `usage-backfilled` event that names the `agent-finished` event it replaces,
//! and every reader of usage goes through [`effective`].

use std::borrow::Cow;
use std::collections::HashMap;

use crate::agents::AdapterKind;
use crate::classify::{classify, RawRun};
use crate::event::{Event, EventPayload};
use crate::usage::{Usage, UsageQuality};

/// The events as they should be read: each corrected run carries its corrected
/// usage, and the stage budget record that follows it the corrected total.
pub fn effective(events: &[Event]) -> Cow<'_, [Event]> {
    let corrections: HashMap<&str, &Usage> = events
        .iter()
        .filter_map(|e| match &e.payload {
            EventPayload::UsageBackfilled { of, usage } => Some((of.as_str(), usage)),
            _ => None,
        })
        .collect();
    if corrections.is_empty() {
        return Cow::Borrowed(events);
    }
    let mut out = events.to_vec();
    out.sort_by(|a, b| (&a.job_id, a.seq).cmp(&(&b.job_id, b.seq)));
    // stage id -> corrected total, until that run's budget record is reached
    let mut totals: HashMap<String, Option<u64>> = HashMap::new();
    for e in &mut out {
        let stage = e.stage_id.clone();
        match &mut e.payload {
            EventPayload::AgentFinished { usage } => {
                if let Some(correct) = corrections.get(e.id.as_str()) {
                    *usage = (*correct).clone();
                    if let Some(stage) = stage {
                        totals.insert(stage, correct.uncached_tokens());
                    }
                }
            }
            EventPayload::StageBudgetRecorded { actual_tokens, .. } => {
                if let Some(total) = stage.and_then(|s| totals.remove(&s)) {
                    *actual_tokens = total;
                }
            }
            _ => {}
        }
    }
    Cow::Owned(out)
}

/// A finished run whose saved output may be read again.
#[derive(Debug, Clone)]
pub struct SavedRun<'a> {
    /// The `agent-finished` event of the run.
    pub finished: &'a Event,
    /// The routing name of the agent that ran.
    pub agent: String,
    pub raw_path: &'a str,
    pub raw_sha256: &'a str,
}

/// Every run in one job's events that saved its raw output.
pub fn saved_runs(events: &[Event]) -> Vec<SavedRun<'_>> {
    /// The path and hash of a saved output.
    type Saved<'a> = Option<(&'a str, &'a str)>;
    // stage id -> the agent of its open run, and what that run saved
    let mut open: HashMap<&str, (&str, Saved<'_>)> = HashMap::new();
    let mut runs = Vec::new();
    for e in events {
        let Some(stage) = e.stage_id.as_deref() else {
            continue;
        };
        match &e.payload {
            EventPayload::AgentInvoked { agent, .. } => {
                open.insert(stage, (agent, None));
            }
            EventPayload::ArtifactRecorded {
                kind, path, sha256, ..
            } if kind == "raw-output" => {
                if let Some((_, raw)) = open.get_mut(stage) {
                    *raw = Some((path, sha256));
                }
            }
            EventPayload::AgentFinished { .. } => {
                if let Some((agent, Some((raw_path, raw_sha256)))) = open.remove(stage) {
                    runs.push(SavedRun {
                        finished: e,
                        agent: agent.to_owned(),
                        raw_path,
                        raw_sha256,
                    });
                }
            }
            _ => {}
        }
    }
    runs
}

/// The `usage-backfilled` payload for `run`, given its raw output as `stdout`,
/// or None when the output says nothing new. `recorded` is the run's usage as
/// [`effective`] reads it today.
pub fn correction(
    run: &SavedRun<'_>,
    recorded: &Usage,
    kind: AdapterKind,
    stdout: &str,
) -> Option<EventPayload> {
    let parsed = classify(
        kind,
        &RawRun {
            exit_code: Some(0),
            stdout,
            stderr: "",
            timed_out: false,
        },
        None,
    )
    .usage;
    if parsed.quality == UsageQuality::Unknown {
        return None;
    }
    let usage = Usage {
        model: recorded.model.clone().or(parsed.model.clone()),
        cost_microusd: parsed.cost_microusd.or(recorded.cost_microusd),
        wall_ms: recorded.wall_ms,
        agent: recorded.agent.clone(),
        candidate_position: recorded.candidate_position,
        ..parsed
    };
    (usage != *recorded).then(|| EventPayload::UsageBackfilled {
        of: run.finished.id.clone(),
        usage,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::budget::SizeTier;
    use crate::budget::{actual_total, samples};
    use crate::event::Actor;
    use crate::id::JobId;
    use crate::stage::fold_stages;

    fn event(seq: u64, stage: &str, payload: EventPayload) -> Event {
        Event {
            id: format!("E{seq}"),
            job_id: JobId::new("J1"),
            stage_id: Some(stage.to_owned()),
            seq,
            ts_ms: 0,
            actor: Actor::Daemon,
            payload,
        }
    }

    /// One Claude run as it was recorded before the fix: zero input.
    fn zero_run() -> Vec<Event> {
        let recorded = Usage {
            input_tokens: Some(0),
            output_tokens: Some(0),
            agent: Some("claude".to_owned()),
            wall_ms: Some(9),
            ..Usage::default()
        };
        vec![
            event(
                1,
                "S1",
                EventPayload::StagePlanned {
                    n: 1,
                    name: "implement".to_owned(),
                },
            ),
            event(
                2,
                "S1",
                EventPayload::AgentInvoked {
                    agent: "claude".to_owned(),
                    template: "implement".to_owned(),
                    version: 1,
                    prompt_sha256: String::new(),
                },
            ),
            event(
                3,
                "S1",
                EventPayload::ArtifactRecorded {
                    kind: "raw-output".to_owned(),
                    path: "raw".to_owned(),
                    sha256: "abc".to_owned(),
                },
            ),
            event(4, "S1", EventPayload::AgentFinished { usage: recorded }),
            event(
                5,
                "S1",
                EventPayload::StageBudgetRecorded {
                    stage: "implement".to_owned(),
                    tier: SizeTier::Small,
                    agent: "claude".to_owned(),
                    estimate_tokens: 1,
                    estimate_wall_ms: 1,
                    actual_tokens: Some(0),
                    actual_wall_ms: Some(9),
                    unknown_token_runs: 0,
                    unknown_cost_runs: 0,
                    estimated_token_runs: 0,
                    estimated_cost_runs: 0,
                },
            ),
        ]
    }

    const RAW: &str = r#"{"type":"result","modelUsage":{"m":{"inputTokens":4,"cacheReadInputTokens":900,"outputTokens":6}}}"#;

    #[test]
    fn a_correction_is_a_new_event_every_reader_applies() {
        let mut events = zero_run();
        let runs = saved_runs(&events);
        assert_eq!(runs.len(), 1);
        let recorded = Usage {
            input_tokens: Some(0),
            agent: Some("claude".to_owned()),
            wall_ms: Some(9),
            ..Usage::default()
        };
        let payload = correction(&runs[0], &recorded, AdapterKind::Claude, RAW);
        assert!(payload.is_some(), "expected a correction");
        let before = events.clone();
        events.extend(payload.map(|p| event(6, "S1", p)));

        assert_eq!(events[..5], before[..], "old events are never edited");
        assert_eq!(actual_total(&events), 10);
        assert_eq!(samples(&events)[0].tokens, 10);
        let usage = fold_stages(&events)[0].usage.clone().unwrap_or_default();
        assert_eq!((usage.input_tokens, usage.wall_ms), (Some(904), Some(9)));

        let current = effective(&events);
        let again = match &current[3].payload {
            EventPayload::AgentFinished { usage } => {
                correction(&saved_runs(&events)[0], usage, AdapterKind::Claude, RAW)
            }
            other => Some(other.clone()),
        };
        assert_eq!(again, None, "running it twice adds nothing");
    }

    #[test]
    fn output_without_counts_is_left_as_recorded() {
        let events = zero_run();
        let runs = saved_runs(&events);
        let nothing = correction(&runs[0], &Usage::default(), AdapterKind::Claude, "");
        assert_eq!(nothing, None);
    }
}
