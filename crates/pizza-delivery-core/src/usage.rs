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
}

impl Total {
    pub fn add(&mut self, part: Option<u64>) {
        match part {
            Some(n) => self.known = Some(self.known.unwrap_or(0).saturating_add(n)),
            None => self.unknown_runs += 1,
        }
    }

    /// The sum as people read it: whole, "at least" the known part, "unknown",
    /// or "-" when nothing ran.
    pub fn text(&self, show: impl Fn(u64) -> String) -> String {
        match (self.known, self.unknown_runs) {
            (None, 0) => "-".to_owned(),
            (None, _) => "unknown".to_owned(),
            (Some(n), 0) => show(n),
            (Some(n), 1) => format!("at least {}, 1 run unknown", show(n)),
            (Some(n), runs) => format!("at least {}, {runs} runs unknown", show(n)),
        }
    }
}

/// One agent run as the ledger has it. A run that never reported back, because
/// it was killed or is still going, has no `finished` event.
#[derive(Debug, Clone, Copy)]
pub struct Run<'a> {
    pub invoked: Option<&'a Event>,
    pub finished: Option<&'a Event>,
}

impl<'a> Run<'a> {
    pub fn usage(&self) -> Option<&'a Usage> {
        match &self.finished?.payload {
            EventPayload::AgentFinished { usage } => Some(usage),
            _ => None,
        }
    }
}

/// Every run in `events`, which are in the order they happened within each job.
pub fn runs(events: &[Event]) -> Vec<Run<'_>> {
    let mut out: Vec<Run<'_>> = vec![];
    // the run of a job and stage that has not finished yet
    let mut open: HashMap<(&str, Option<&str>), usize> = HashMap::new();
    for e in events {
        let key = (e.job_id.as_str(), e.stage_id.as_deref());
        match &e.payload {
            EventPayload::AgentInvoked { .. } => {
                open.insert(key, out.len());
                out.push(Run {
                    invoked: Some(e),
                    finished: None,
                });
            }
            EventPayload::AgentFinished { .. } => match open.remove(&key) {
                Some(i) => out[i].finished = Some(e),
                None => out.push(Run {
                    invoked: None,
                    finished: Some(e),
                }),
            },
            _ => {}
        }
    }
    out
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
        spend.tokens.add(usage.and_then(Usage::total_tokens));
        spend.cost_microusd.add(usage.and_then(|u| u.cost_microusd));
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
