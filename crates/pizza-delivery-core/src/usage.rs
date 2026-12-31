use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::backfill::effective;
use crate::event::{Event, EventPayload};

/// How far the token counts of a [`Usage`] can be trusted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum UsageQuality {
    /// The agent reported them.
    Reported,
    /// Added up from partial output, because the run never reported a total.
    Estimated,
    #[default]
    Unknown,
}

/// What one agent run spent. A `None` count is unknown, never zero.
///
/// `input_tokens` is all input: fresh, cache write and cache read together.
/// `output_tokens` is all output, of which `reasoning_tokens` is a part.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct Usage {
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub input_tokens: Option<u64>,
    #[serde(default)]
    pub output_tokens: Option<u64>,
    #[serde(default)]
    pub cost_microusd: Option<u64>,
    #[serde(default)]
    pub wall_ms: Option<u64>,
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub candidate_position: Option<u32>,
    #[serde(default)]
    pub fresh_input_tokens: Option<u64>,
    #[serde(default)]
    pub cache_write_tokens: Option<u64>,
    #[serde(default)]
    pub cache_read_tokens: Option<u64>,
    #[serde(default)]
    pub reasoning_tokens: Option<u64>,
    #[serde(default)]
    pub quality: UsageQuality,
}

/// Token counts as one CLI splits them. `output` includes `reasoning`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub fresh: u64,
    pub cache_write: Option<u64>,
    pub cache_read: Option<u64>,
    pub output: u64,
    pub reasoning: Option<u64>,
}

impl Usage {
    pub fn counted(counts: Counts, quality: UsageQuality) -> Usage {
        let cached = counts.cache_write.unwrap_or(0) + counts.cache_read.unwrap_or(0);
        Usage {
            fresh_input_tokens: Some(counts.fresh),
            cache_write_tokens: counts.cache_write,
            cache_read_tokens: counts.cache_read,
            input_tokens: Some(counts.fresh + cached),
            output_tokens: Some(counts.output),
            reasoning_tokens: counts.reasoning,
            quality,
            ..Usage::default()
        }
    }

    /// Input and output together, when both are known.
    pub fn total_tokens(&self) -> Option<u64> {
        self.input_tokens
            .zip(self.output_tokens)
            .map(|(i, o)| i.saturating_add(o))
    }

    /// The tokens that count toward a token cap and its estimates: fresh input,
    /// cache write and output, never cache reads.
    pub fn uncached_tokens(&self) -> Option<u64> {
        self.total_tokens()
            .map(|t| t.saturating_sub(self.cache_read_tokens.unwrap_or(0)))
    }
}

/// A sum over runs that keeps count of the runs it could not include, so that a
/// partial sum is never read as the whole.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct Total {
    /// The sum of the known parts. None when no part is known.
    pub known: Option<u64>,
    pub unknown_runs: u32,
    #[serde(default)]
    pub estimated_runs: u32,
}

impl Total {
    pub fn add(&mut self, part: Option<u64>, quality: UsageQuality) {
        match part {
            Some(n) => {
                self.known = Some(self.known.unwrap_or(0).saturating_add(n));
                self.estimated_runs += u32::from(quality == UsageQuality::Estimated);
            }
            None => self.unknown_runs += 1,
        }
    }

    /// The sum as people read it, with counts for missing and estimated runs.
    pub fn text(&self, show: impl Fn(u64) -> String) -> String {
        let Some(known) = self.known else {
            return if self.unknown_runs == 0 {
                "-"
            } else {
                "unknown"
            }
            .to_owned();
        };
        let mut text = show(known);
        if self.unknown_runs > 0 {
            text.insert_str(0, "at least ");
        }
        for (count, quality) in [
            (self.unknown_runs, "unknown"),
            (self.estimated_runs, "estimated"),
        ] {
            if count > 0 {
                let noun = if count == 1 { "run" } else { "runs" };
                text.push_str(&format!(", {count} {noun} {quality}"));
            }
        }
        text
    }
}

/// One ended agent run. Its finish event can be missing after an interruption.
#[derive(Debug, Clone, Copy)]
pub struct Run<'a> {
    pub invoked: Option<&'a Event>,
    pub finished: Option<&'a Event>,
    ended: bool,
}

impl<'a> Run<'a> {
    pub fn quality(&self) -> UsageQuality {
        self.usage().map(|usage| usage.quality).unwrap_or_default()
    }

    pub fn usage(&self) -> Option<&'a Usage> {
        match &self.finished?.payload {
            EventPayload::AgentFinished { usage } => Some(usage),
            _ => None,
        }
    }
}

/// Runs that have ended, in ledger order. Pending invocations have no final
/// usage yet and are omitted until the run or its enclosing claim ends.
pub fn runs(events: &[Event]) -> Vec<Run<'_>> {
    let mut out: Vec<Run<'_>> = vec![];
    let mut open: HashMap<(&str, Option<&str>), usize> = HashMap::new();
    for e in events {
        let key = (e.job_id.as_str(), e.stage_id.as_deref());
        match &e.payload {
            EventPayload::AgentInvoked { .. } => {
                if let Some(i) = open.insert(key, out.len()) {
                    out[i].ended = true;
                }
                out.push(Run {
                    invoked: Some(e),
                    finished: None,
                    ended: false,
                });
            }
            EventPayload::AgentFinished { .. } => match open.remove(&key) {
                Some(i) => {
                    out[i].finished = Some(e);
                    out[i].ended = true;
                }
                None => out.push(Run {
                    invoked: None,
                    finished: Some(e),
                    ended: true,
                }),
            },
            EventPayload::StageClaimed { .. }
            | EventPayload::StageSucceeded { .. }
            | EventPayload::StageFailed { .. }
            | EventPayload::StageRetried { .. }
            | EventPayload::LeaseExpired { .. }
            | EventPayload::LeaseReleased { .. } => {
                if let Some(i) = open.remove(&key) {
                    out[i].ended = true;
                }
            }
            EventPayload::JobCompleted { .. }
            | EventPayload::JobCancelled { .. }
            | EventPayload::JobFailed { .. }
            | EventPayload::JobParked { .. }
            | EventPayload::JobNeedsHuman { .. } => {
                // A cancelled agent can report its usage while it shuts down.
                for ((job, _), i) in &open {
                    if *job == key.0 {
                        out[*i].ended = true;
                    }
                }
            }
            _ => {}
        }
    }
    out.into_iter().filter(|run| run.ended).collect()
}

/// What all the runs of a job spent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct Spend {
    pub tokens: Total,
    pub cost_microusd: Total,
}

pub fn job_spend(events: &[Event]) -> Spend {
    let events = effective(events);
    let mut spend = Spend::default();
    for run in runs(&events) {
        let usage = run.usage();
        let quality = run.quality();
        spend
            .tokens
            .add(usage.and_then(Usage::total_tokens), quality);
        spend
            .cost_microusd
            .add(usage.and_then(|u| u.cost_microusd), quality);
    }
    spend
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Actor;
    use crate::id::JobId;

    fn events(payloads: Vec<EventPayload>) -> Vec<Event> {
        payloads
            .into_iter()
            .enumerate()
            .map(|(seq, payload)| Event {
                id: format!("E{seq}"),
                job_id: JobId::new("J1"),
                stage_id: Some("S1".to_owned()),
                seq: seq as u64,
                ts_ms: 0,
                actor: Actor::Daemon,
                payload,
            })
            .collect()
    }

    fn invoked() -> EventPayload {
        EventPayload::AgentInvoked {
            agent: "a".to_owned(),
            template: "implement".to_owned(),
            version: 1,
            prompt_sha256: String::new(),
        }
    }

    fn finished(cost: Option<u64>) -> EventPayload {
        EventPayload::AgentFinished {
            usage: Usage {
                cost_microusd: cost,
                ..Usage::default()
            },
        }
    }

    fn dollars(n: u64) -> String {
        format!("${:.2}", n as f64 / 1_000_000.0)
    }

    #[test]
    fn a_sum_with_unknown_runs_is_a_minimum_that_counts_them() {
        // one priced run, one without a price, one that never reported back
        let spend = job_spend(&events(vec![
            invoked(),
            finished(Some(1_200_000)),
            invoked(),
            finished(None),
            invoked(),
            EventPayload::JobCancelled {},
        ]));

        assert_eq!(
            spend.cost_microusd.text(dollars),
            "at least $1.20, 2 runs unknown"
        );
        assert_eq!(spend.tokens.text(|n| n.to_string()), "unknown");
    }

    #[test]
    fn only_a_sum_of_known_runs_is_shown_as_the_total() {
        let spend = job_spend(&events(vec![invoked(), finished(Some(500_000))]));

        assert_eq!(spend.cost_microusd.text(dollars), "$0.50");
        assert_eq!(job_spend(&[]).cost_microusd.text(dollars), "-");
    }
}
