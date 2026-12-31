use serde::{Deserialize, Serialize};

use crate::event::{Event, EventPayload};
use crate::id::JobId;
use crate::schedule::Priority;
use crate::triage::TriageOptions;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum JobState {
    Queued,
    Running,
    WaitingForQuota,
    Completed,
    Failed,
    NeedsHuman,
    Cancelled,
}

impl JobState {
    pub fn as_str(self) -> &'static str {
        match self {
            JobState::Queued => "queued",
            JobState::Running => "running",
            JobState::WaitingForQuota => "waiting-for-quota",
            JobState::Completed => "completed",
            JobState::Failed => "failed",
            JobState::NeedsHuman => "needs-human",
            JobState::Cancelled => "cancelled",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Job {
    pub id: JobId,
    pub state: JobState,
    pub prompt: String,
    pub repo: Option<String>,
    pub priority: Priority,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<TriageOptions>,
    pub submitted_at_ms: i64,
    pub last_seq: u64,
}

fn next_state(current: JobState, payload: &EventPayload) -> JobState {
    // A finished job stays finished: a stale run that outlives its lease can
    // still append events, and they must not resurrect the job.
    if matches!(
        current,
        JobState::Cancelled | JobState::Failed | JobState::Completed | JobState::NeedsHuman
    ) {
        return current;
    }
    match payload {
        EventPayload::JobCancelled {} => JobState::Cancelled,
        EventPayload::StageClaimed { .. } => JobState::Running,
        EventPayload::StageRetried { .. } | EventPayload::StageSucceeded {} => JobState::Queued,
        EventPayload::JobParked { .. } => JobState::WaitingForQuota,
        EventPayload::JobCompleted {} => JobState::Completed,
        EventPayload::JobFailed { .. } => JobState::Failed,
        EventPayload::JobNeedsHuman { .. } => JobState::NeedsHuman,
        _ => current,
    }
}

fn repo_after(current: Option<String>, payload: &EventPayload) -> Option<String> {
    match payload {
        EventPayload::TriageCompleted { triage } => Some(triage.repo.path.clone()),
        _ => current,
    }
}

pub fn apply(state: Option<Job>, event: &Event) -> Option<Job> {
    match (&event.payload, state) {
        (
            EventPayload::JobSubmitted {
                prompt,
                repo,
                priority,
                options,
                ..
            },
            None,
        ) => Some(Job {
            id: event.job_id.clone(),
            state: JobState::Queued,
            prompt: prompt.clone(),
            repo: repo.clone(),
            priority: *priority,
            options: options.clone(),
            submitted_at_ms: event.ts_ms,
            last_seq: event.seq,
        }),
        (payload, Some(job)) => Some(Job {
            state: next_state(job.state, payload),
            repo: repo_after(job.repo.clone(), payload),
            last_seq: event.seq,
            ..job
        }),
        (_, None) => None,
    }
}

pub fn fold<'a>(events: impl IntoIterator<Item = &'a Event>) -> Option<Job> {
    events.into_iter().fold(None, apply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Actor;

    fn submitted(seq: u64) -> Event {
        Event {
            id: format!("e{seq}"),
            job_id: JobId::new("J1"),
            stage_id: None,
            seq,
            ts_ms: 42,
            actor: Actor::Human,
            payload: EventPayload::JobSubmitted {
                prompt: "do it".into(),
                repo: Some("/r".into()),
                priority: Priority::High,
                follow_up: None,
                options: None,
            },
        }
    }

    #[test]
    fn a_cancelled_job_stays_cancelled_whatever_the_dying_stage_reports() {
        let history = [
            submitted(1),
            after(2, EventPayload::JobCancelled {}),
            after(3, EventPayload::JobFailed { reason: "x".into() }),
        ];
        assert_eq!(fold(&history).map(|j| j.state), Some(JobState::Cancelled));
    }

    #[test]
    fn the_priority_of_the_submission_is_kept_on_the_job() {
        assert_eq!(
            fold(&[submitted(1)]).map(|j| j.priority),
            Some(Priority::High)
        );
    }

    fn after(seq: u64, payload: EventPayload) -> Event {
        Event {
            payload,
            ..submitted(seq)
        }
    }

    #[test]
    fn submission_folds_into_a_queued_job() {
        let job = fold(&[submitted(1)]);
        assert_eq!(
            job,
            Some(Job {
                id: JobId::new("J1"),
                state: JobState::Queued,
                prompt: "do it".into(),
                repo: Some("/r".into()),
                priority: Priority::High,
                options: None,
                submitted_at_ms: 42,
                last_seq: 1
            })
        );
    }

    #[test]
    fn a_parked_job_waits_for_quota_until_a_claim_resumes_it() {
        let claimed = EventPayload::StageClaimed {
            holder: "w".into(),
            attempt: 1,
            lease_expires_ms: 9,
        };
        let parked = EventPayload::JobParked {
            until_ms: 5,
            reason: "q".into(),
        };
        let state = |events: &[Event]| fold(events).map(|j| j.state);
        let mut history = vec![submitted(1), after(2, claimed.clone()), after(3, parked)];
        assert_eq!(state(&history), Some(JobState::WaitingForQuota));
        history.push(after(4, claimed));
        assert_eq!(state(&history), Some(JobState::Running));
    }

    #[test]
    fn claim_runs_retry_requeues_and_completion_finishes_the_job() {
        let claimed = EventPayload::StageClaimed {
            holder: "w".into(),
            attempt: 1,
            lease_expires_ms: 9,
        };
        let retried = EventPayload::StageRetried {
            reason: "r".into(),
            cause: Default::default(),
        };
        let history = [
            submitted(1),
            after(2, claimed.clone()),
            after(3, retried),
            after(4, claimed),
            after(5, EventPayload::JobCompleted {}),
        ];
        let states: Vec<JobState> = (1..=history.len())
            .filter_map(|n| fold(&history[..n]).map(|j| j.state))
            .skip(1)
            .collect();
        assert_eq!(
            states,
            vec![
                JobState::Running,
                JobState::Queued,
                JobState::Running,
                JobState::Completed
            ]
        );
    }

    #[test]
    fn triage_sets_the_repo_and_needs_human_parks_the_job() {
        let triage = crate::triage::triage(
            "fix it",
            crate::triage::Resolution {
                path: "/found".into(),
                confidence: 90,
                alternatives: vec![],
            },
        );
        let history = [
            submitted(1),
            after(2, EventPayload::TriageCompleted { triage }),
            after(3, EventPayload::JobNeedsHuman { reason: "x".into() }),
        ];
        let job = fold(&history[..2]);
        assert_eq!(job.map(|j| j.repo), Some(Some("/found".to_owned())));
        let parked = fold(&history);
        assert_eq!(parked.map(|j| j.state), Some(JobState::NeedsHuman));
    }

    #[test]
    fn empty_history_has_no_job() {
        assert_eq!(fold(&[]), None);
    }

    #[test]
    fn fold_copies_options_from_the_submitted_event() {
        let options = TriageOptions {
            report_only: true,
            ..Default::default()
        };
        let mut event = submitted(1);
        if let EventPayload::JobSubmitted { options: o, .. } = &mut event.payload {
            *o = Some(options.clone());
        }
        assert_eq!(fold(&[event]).and_then(|j| j.options), Some(options));
        assert_eq!(fold(&[submitted(1)]).and_then(|j| j.options), None);
    }

    // Terminal-state scenario model. A terminal event ends the job; no later
    // event (a stale agent run can keep appending) may change the folded state.
    //
    // terminal event | any late event: JobParked, StageSucceeded, StageRetried,
    //                | StageClaimed, AgentFinished, QuotaSignal, AgentFellBack,
    //                | JobFailed again
    // ---------------+------------------------------------------------------
    // JobFailed      | Failed     (next_claim == None)
    // JobCancelled   | Cancelled  (next_claim == None)
    // JobCompleted   | Completed  (next_claim == None)
    // JobNeedsHuman  | NeedsHuman (next_claim == None)
    //
    // fold_stages: stage views stay as they were at the terminal event.
    fn late_events() -> Vec<(&'static str, EventPayload)> {
        vec![
            (
                "job-parked",
                EventPayload::JobParked {
                    until_ms: 5,
                    reason: "q".into(),
                },
            ),
            ("stage-succeeded", EventPayload::StageSucceeded {}),
            (
                "stage-retried",
                EventPayload::StageRetried {
                    reason: "r".into(),
                    cause: Default::default(),
                },
            ),
            (
                "stage-claimed",
                EventPayload::StageClaimed {
                    holder: "w".into(),
                    attempt: 2,
                    lease_expires_ms: 9,
                },
            ),
            (
                "agent-finished",
                EventPayload::AgentFinished {
                    usage: Default::default(),
                },
            ),
            (
                "usage-backfilled",
                EventPayload::UsageBackfilled {
                    of: "E1".to_owned(),
                    usage: Default::default(),
                },
            ),
            (
                "quota-signal",
                EventPayload::QuotaSignal {
                    agent: "claude".into(),
                    model: None,
                    status: crate::quota::QuotaStatus::Exhausted,
                    utilization_permille: None,
                    resets_at_ms: Some(5),
                    reset_known: true,
                },
            ),
            (
                "agent-fell-back",
                EventPayload::AgentFellBack {
                    agent: "codex".into(),
                    reason: "quota".into(),
                },
            ),
            (
                "job-failed-again",
                EventPayload::JobFailed {
                    reason: "again".into(),
                },
            ),
        ]
    }

    fn terminal_events() -> Vec<(EventPayload, JobState)> {
        vec![
            (
                EventPayload::JobFailed { reason: "x".into() },
                JobState::Failed,
            ),
            (EventPayload::JobCancelled {}, JobState::Cancelled),
            (EventPayload::JobCompleted {}, JobState::Completed),
            (
                EventPayload::JobNeedsHuman { reason: "x".into() },
                JobState::NeedsHuman,
            ),
        ]
    }

    #[test]
    fn a_terminal_state_sticks_whatever_late_event_follows() {
        let mut broken = Vec::new();
        for (terminal, expected) in terminal_events() {
            for (name, late) in late_events() {
                let history = [submitted(1), after(2, terminal.clone()), after(3, late)];
                let got = fold(&history).map(|j| j.state);
                if got != Some(expected) {
                    broken.push(format!("{expected:?} then {name} folded to {got:?}"));
                }
            }
        }
        assert!(broken.is_empty(), "terminal state resurrected: {broken:#?}");
    }

    #[test]
    fn a_failed_job_hit_by_a_stale_agent_runs_events_never_looks_parked() {
        let history = [
            submitted(1),
            after(
                2,
                EventPayload::StageClaimed {
                    holder: "w".into(),
                    attempt: 1,
                    lease_expires_ms: 9,
                },
            ),
            after(3, EventPayload::JobFailed { reason: "x".into() }),
            after(
                4,
                EventPayload::AgentFellBack {
                    agent: "codex".into(),
                    reason: "quota".into(),
                },
            ),
            after(
                5,
                EventPayload::JobParked {
                    until_ms: 99,
                    reason: "q".into(),
                },
            ),
        ];
        assert_eq!(fold(&history).map(|j| j.state), Some(JobState::Failed));
    }
}
