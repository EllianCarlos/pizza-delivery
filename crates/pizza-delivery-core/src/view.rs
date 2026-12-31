use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::api::JobView;
use crate::budget::{SizeTier, StageEstimate};
use crate::event::{Actor, Event, EventPayload};
use crate::inbox::InboxEntry;
use crate::job::JobState;
use crate::quota::QuotaView;
use crate::stage::{fold_stages, StageView};
use crate::triage::current_plan;

pub const BOARD_COLUMNS: [JobState; 7] = [
    JobState::Queued,
    JobState::Running,
    JobState::WaitingForQuota,
    JobState::NeedsHuman,
    JobState::Completed,
    JobState::Failed,
    JobState::Cancelled,
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct JobsView {
    pub jobs: Vec<JobView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BoardColumn {
    pub state: JobState,
    pub jobs: Vec<JobView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BoardView {
    pub columns: Vec<BoardColumn>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PlanStageView {
    pub name: String,
    pub reason: String,
    pub tier: Option<SizeTier>,
    pub estimated_tokens: Option<u64>,
    pub estimated_wall_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PlanView {
    pub stages: Vec<PlanStageView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EventView {
    pub cursor: u64,
    pub id: String,
    pub job_id: String,
    pub stage_id: Option<String>,
    pub seq: u64,
    pub ts_ms: i64,
    pub actor: Actor,
    pub kind: String,
    #[ts(type = "unknown")]
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EventsView {
    pub events: Vec<EventView>,
    pub next: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct JobDetailView {
    pub job: JobView,
    pub plan: PlanView,
    pub stages: Vec<StageView>,
    pub feedback: Vec<InboxEntry>,
    pub events: Vec<EventView>,
    pub pull_requests: Vec<PullRequestView>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum PrState {
    Open,
    Merged,
    NotMerged,
}

/// One pull request a job opened, folded from the ledger and unique by URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PullRequestView {
    pub url: String,
    pub state: PrState,
    /// Why it was not merged; only set while `state` is `not-merged`.
    pub reason: Option<String>,
    pub branch: Option<String>,
    /// Whether CI was ever red on it (a fix round may have cleared it since).
    pub ci_red: bool,
}

/// The pull requests of one job in the order they first appeared. The latest
/// event about a URL decides its state; a red CI sticks once seen.
pub fn pull_requests(events: &[Event]) -> Vec<PullRequestView> {
    let mut prs: Vec<PullRequestView> = Vec::new();
    let mut last: Option<usize> = None;
    let slot = |prs: &mut Vec<PullRequestView>, url: &str| -> usize {
        let at = prs.iter().position(|p| p.url == url).unwrap_or_else(|| {
            prs.push(PullRequestView {
                url: url.to_owned(),
                state: PrState::Open,
                reason: None,
                branch: None,
                ci_red: false,
            });
            prs.len() - 1
        });
        at
    };
    for event in events {
        match &event.payload {
            EventPayload::SandboxAudit {
                pr_url: Some(url),
                pushed_ref,
                ..
            } => {
                let at = slot(&mut prs, url);
                if pushed_ref.is_some() {
                    prs[at].branch = pushed_ref.clone();
                }
                last = Some(at);
            }
            EventPayload::PrMerged { pr_url } => {
                let at = slot(&mut prs, pr_url);
                prs[at].state = PrState::Merged;
                prs[at].reason = None;
                last = Some(at);
            }
            EventPayload::PrNotMerged {
                pr_url: Some(url),
                reason,
            } => {
                let at = slot(&mut prs, url);
                prs[at].state = PrState::NotMerged;
                prs[at].reason = Some(reason.clone());
                prs[at].ci_red |= reason.starts_with("checks failing");
                last = Some(at);
            }
            // The CI fix round records its failure report right after the PR.
            EventPayload::ArtifactRecorded { kind, .. } if kind == "ci-failure" => {
                if let Some(at) = last {
                    prs[at].ci_red = true;
                }
            }
            _ => {}
        }
    }
    prs
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ArtifactView {
    pub index: u32,
    pub kind: String,
    pub path: String,
    pub sha256: String,
}

/// Everything the job page needs in one response: the job detail plus its artifact list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct JobFullView {
    #[serde(flatten)]
    #[ts(flatten)]
    pub detail: JobDetailView,
    pub artifacts: Vec<ArtifactView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct QuotaPanelView {
    pub agents: Vec<QuotaView>,
    pub now_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct InboxView {
    pub entries: Vec<InboxEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SubmittedView {
    pub id: String,
    pub short_id: String,
    /// Set by a cancel that could not undo something already pushed or opened.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub notice: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RepliedView {
    pub id: String,
    pub short_id: String,
    pub answered: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DismissedView {
    pub entries: Vec<String>,
}

/// What a job has already put outside this machine, for its owner to hear when
/// it is cancelled. `None` when nothing was pushed, opened or merged.
pub fn cancel_report(events: &[Event]) -> Option<String> {
    let prs = pull_requests(events);
    let mut lines: Vec<String> = prs
        .iter()
        .map(|pr| {
            if pr.state == PrState::Merged {
                format!(
                    "the pull request {} was already merged; cancelling does not undo that",
                    pr.url
                )
            } else {
                format!(
                    "the pull request {} stays open; it was not merged or closed",
                    pr.url
                )
            }
        })
        .collect();
    for event in events {
        if let EventPayload::SandboxAudit {
            pushed_ref: Some(pushed),
            ..
        } = &event.payload
        {
            let line = format!("the branch {pushed} was already pushed and was not deleted");
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
    }
    (!lines.is_empty()).then(|| format!("Cancelled, but {}.", lines.join("; ")))
}

/// The inbox note that carries a cancel report to the owner.
pub fn cancel_note(report: String) -> EventPayload {
    EventPayload::FeedbackRecorded {
        kind: "risk".to_owned(),
        severity: "medium".to_owned(),
        text: report,
        confidence: None,
        alternatives: vec![],
        impact: Some("close or keep what is named; nothing was deleted".to_owned()),
        evidence: None,
    }
}

pub fn jobs_view(jobs: &[JobView], state: Option<JobState>) -> JobsView {
    JobsView {
        jobs: jobs
            .iter()
            .filter(|j| state.map_or(true, |s| j.state == s))
            .cloned()
            .collect(),
    }
}

pub fn board_view(jobs: &[JobView]) -> BoardView {
    BoardView {
        columns: BOARD_COLUMNS
            .iter()
            .map(|&state| BoardColumn {
                state,
                jobs: jobs_view(jobs, Some(state)).jobs,
            })
            .collect(),
    }
}

pub fn event_view(cursor: u64, event: &Event) -> EventView {
    let payload = serde_json::to_value(event)
        .ok()
        .and_then(|mut v| v.get_mut("payload").map(serde_json::Value::take))
        .unwrap_or(serde_json::Value::Null);
    EventView {
        cursor,
        id: event.id.clone(),
        job_id: event.job_id.as_str().to_owned(),
        stage_id: event.stage_id.clone(),
        seq: event.seq,
        ts_ms: event.ts_ms,
        actor: event.actor,
        kind: event.payload.kind().to_owned(),
        payload,
    }
}

pub fn event_from_view(view: &EventView) -> Option<Event> {
    let payload = if view.payload.is_null() {
        serde_json::json!({})
    } else {
        view.payload.clone()
    };
    serde_json::from_value(serde_json::json!({
        "id": view.id,
        "job_id": view.job_id,
        "stage_id": view.stage_id,
        "seq": view.seq,
        "ts_ms": view.ts_ms,
        "actor": view.actor,
        "kind": view.kind,
        "payload": payload,
    }))
    .ok()
}

pub fn events_view(entries: &[(u64, Event)]) -> EventsView {
    EventsView {
        events: entries.iter().map(|(c, e)| event_view(*c, e)).collect(),
        next: entries.last().map_or(0, |(c, _)| *c),
    }
}

pub fn plan_view(events: &[Event]) -> PlanView {
    let estimates: Vec<&StageEstimate> = events
        .iter()
        .filter_map(|e| match &e.payload {
            EventPayload::BudgetEstimated { stages } => Some(stages),
            _ => None,
        })
        .next_back()
        .map(|stages| stages.iter().collect())
        .unwrap_or_default();
    PlanView {
        stages: current_plan(events)
            .into_iter()
            .map(|planned| {
                let estimate = estimates.iter().find(|e| e.stage == planned.name);
                PlanStageView {
                    name: planned.name,
                    reason: planned.reason,
                    tier: estimate.map(|e| e.tier),
                    estimated_tokens: estimate.map(|e| e.tokens),
                    estimated_wall_ms: estimate.map(|e| e.wall_ms),
                }
            })
            .collect(),
    }
}

pub fn job_detail(job: JobView, events: &[(u64, Event)], inbox: &[InboxEntry]) -> JobDetailView {
    let plain: Vec<Event> = events.iter().map(|(_, e)| e.clone()).collect();
    JobDetailView {
        feedback: inbox.iter().filter(|e| e.job == job.id).cloned().collect(),
        plan: plan_view(&plain),
        stages: fold_stages(&plain),
        events: events.iter().map(|(c, e)| event_view(*c, e)).collect(),
        pull_requests: pull_requests(&plain),
        job,
    }
}

pub fn artifact_views(events: &[Event]) -> Vec<ArtifactView> {
    events
        .iter()
        .filter_map(|e| match &e.payload {
            EventPayload::ArtifactRecorded { kind, path, sha256 } => Some((kind, path, sha256)),
            _ => None,
        })
        .enumerate()
        .map(|(index, (kind, path, sha256))| ArtifactView {
            index: index as u32,
            kind: kind.clone(),
            path: path.clone(),
            sha256: sha256.clone(),
        })
        .collect()
}

pub fn job_full(job: JobView, events: &[(u64, Event)], inbox: &[InboxEntry]) -> JobFullView {
    let plain: Vec<Event> = events.iter().map(|(_, e)| e.clone()).collect();
    JobFullView {
        artifacts: artifact_views(&plain),
        detail: job_detail(job, events, inbox),
    }
}

pub fn quota_panel(agents: Vec<QuotaView>, now_ms: i64) -> QuotaPanelView {
    QuotaPanelView { agents, now_ms }
}

impl PullRequestView {
    /// The state as one phrase: `open`, `merged`, or `not merged: <reason>`,
    /// followed by `, CI was red` when it was.
    pub fn summary(&self) -> String {
        let state = match (&self.state, &self.reason) {
            (PrState::Open, _) => "open".to_owned(),
            (PrState::Merged, _) => "merged".to_owned(),
            (PrState::NotMerged, Some(reason)) => format!("not merged: {reason}"),
            (PrState::NotMerged, None) => "not merged".to_owned(),
        };
        if self.ci_red {
            format!("{state}, CI was red")
        } else {
            state
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::JobId;
    use crate::triage::{PlannedStage, Resolution, Template, Triage};

    fn job(id: &str, state: JobState) -> JobView {
        JobView {
            id: JobId::new(id),
            short_id: id.to_owned(),
            state,
            prompt: format!("prompt {id}"),
            submitted_at_ms: 1,
        }
    }

    fn event(seq: u64, payload: EventPayload) -> Event {
        Event {
            id: format!("e{seq}"),
            job_id: JobId::new("j1"),
            stage_id: None,
            seq,
            ts_ms: seq as i64,
            actor: Actor::Daemon,
            payload,
        }
    }

    fn triaged(stages: &[(&str, &str)]) -> EventPayload {
        EventPayload::TriageCompleted {
            triage: Triage {
                repo: Resolution {
                    path: "/p/r".into(),
                    confidence: 100,
                    alternatives: vec![],
                },
                template: Template::BugFix,
                plan: stages
                    .iter()
                    .map(|(name, reason)| PlannedStage {
                        name: (*name).into(),
                        reason: (*reason).into(),
                    })
                    .collect(),
                risk_flags: vec![],
                task: "t".into(),
            },
        }
    }

    fn estimated(stage: &str, tier: SizeTier, tokens: u64) -> EventPayload {
        EventPayload::BudgetEstimated {
            stages: vec![StageEstimate {
                stage: stage.into(),
                tier,
                tokens,
                wall_ms: tokens * 10,
            }],
        }
    }

    #[test]
    fn board_groups_jobs_into_one_column_per_state() {
        let jobs = [
            job("a", JobState::Queued),
            job("b", JobState::Running),
            job("c", JobState::Queued),
        ];
        let board = board_view(&jobs);
        let ids = |state: JobState| -> Vec<String> {
            board
                .columns
                .iter()
                .find(|c| c.state == state)
                .map(|c| c.jobs.iter().map(|j| j.short_id.clone()).collect())
                .unwrap_or_default()
        };
        assert_eq!(board.columns.len(), 7);
        assert_eq!(ids(JobState::Queued), ["a", "c"]);
        assert_eq!(ids(JobState::Running), ["b"]);
        assert!(ids(JobState::Completed).is_empty());
    }

    #[test]
    fn jobs_filter_by_state() {
        let jobs = [job("a", JobState::Queued), job("b", JobState::Failed)];
        let only = jobs_view(&jobs, Some(JobState::Failed));
        assert_eq!(only.jobs.len(), 1);
        assert_eq!(only.jobs[0].short_id, "b");
        assert_eq!(jobs_view(&jobs, None).jobs.len(), 2);
    }

    #[test]
    fn plan_carries_reasons_and_the_latest_estimates() {
        let events = [
            event(
                1,
                triaged(&[("disambiguate", "clarify"), ("implement", "build")]),
            ),
            event(2, estimated("disambiguate", SizeTier::Small, 100)),
            event(3, estimated("disambiguate", SizeTier::Medium, 900)),
        ];
        let plan = plan_view(&events);
        assert_eq!(plan.stages.len(), 2);
        assert_eq!(plan.stages[0].reason, "clarify");
        assert_eq!(plan.stages[0].tier, Some(SizeTier::Medium));
        assert_eq!(plan.stages[0].estimated_tokens, Some(900));
        assert_eq!(plan.stages[0].estimated_wall_ms, Some(9000));
        assert_eq!(plan.stages[1].estimated_tokens, None);
    }

    #[test]
    fn plan_is_empty_before_triage() {
        assert!(plan_view(&[]).stages.is_empty());
    }

    #[test]
    fn event_view_exposes_cursor_kind_and_payload() {
        let e = event(
            3,
            EventPayload::JobFailed {
                reason: "boom".into(),
            },
        );
        let v = event_view(42, &e);
        assert_eq!(v.cursor, 42);
        assert_eq!(v.kind, "job-failed");
        assert_eq!(v.payload["reason"], "boom");
        assert_eq!(v.job_id, "j1");
    }

    #[test]
    fn an_event_view_converts_back_to_the_event_it_came_from() {
        let e = event(
            3,
            EventPayload::JobFailed {
                reason: "boom".into(),
            },
        );
        assert_eq!(event_from_view(&event_view(7, &e)), Some(e));
        let done = event(4, EventPayload::JobCompleted {});
        assert_eq!(event_from_view(&event_view(8, &done)), Some(done));
    }

    #[test]
    fn events_view_next_is_the_last_cursor() {
        let e = event(1, EventPayload::JobCompleted {});
        assert_eq!(events_view(&[(5, e.clone()), (9, e)]).next, 9);
        assert_eq!(events_view(&[]).next, 0);
    }

    #[test]
    fn job_detail_keeps_only_the_jobs_own_feedback() {
        let entry = |job: &str| InboxEntry {
            id: format!("f-{job}"),
            short_id: String::new(),
            job: JobId::new(job),
            kind: "question".into(),
            severity: "low".into(),
            text: "?".into(),
            confidence: None,
            alternatives: vec![],
            impact: None,
            evidence: None,
            status: crate::inbox::EntryStatus::Open,
            answered_by: None,
        };
        let detail = job_detail(
            job("j1", JobState::Queued),
            &[(1, event(1, triaged(&[("disambiguate", "x")])))],
            &[entry("j1"), entry("j2")],
        );
        assert_eq!(detail.feedback.len(), 1);
        assert_eq!(detail.plan.stages.len(), 1);
        assert_eq!(detail.events[0].cursor, 1);
    }

    #[test]
    fn job_full_adds_artifacts_in_ledger_order_to_the_detail() {
        let artifact = |seq: u64, path: &str| {
            (
                seq,
                event(
                    seq,
                    EventPayload::ArtifactRecorded {
                        kind: "spec".into(),
                        path: path.into(),
                        sha256: "ab".into(),
                    },
                ),
            )
        };
        let events = [
            (1, event(1, triaged(&[("disambiguate", "x")]))),
            artifact(2, "a.md"),
            artifact(3, "b.md"),
        ];
        let full = job_full(job("j1", JobState::Queued), &events, &[]);
        assert_eq!(full.detail.events.len(), 3);
        let paths: Vec<_> = full
            .artifacts
            .iter()
            .map(|a| (a.index, a.path.as_str()))
            .collect();
        assert_eq!(paths, [(0, "a.md"), (1, "b.md")]);
        let json = serde_json::to_value(&full).unwrap_or_default();
        assert!(json["job"].is_object() && json["stages"].is_array());
        assert_eq!(json["artifacts"][1]["kind"], "spec");
    }

    fn audit(url: Option<&str>, branch: Option<&str>) -> EventPayload {
        EventPayload::SandboxAudit {
            profile_hash: String::new(),
            mounts: vec![],
            egress_allowlist: vec![],
            blocked_requests: vec![],
            mcp_activations: vec![],
            diff_policy_result: None,
            pushed_ref: branch.map(Into::into),
            pr_url: url.map(Into::into),
        }
    }

    #[test]
    fn a_cancel_report_names_what_left_the_machine_and_where() {
        assert_eq!(cancel_report(&[event(1, audit(None, None))]), None);
        let pushed = cancel_report(&[event(1, audit(None, Some("origin/pizza/J")))]);
        assert_eq!(
            pushed.as_deref(),
            Some(
                "Cancelled, but the branch origin/pizza/J was already pushed and was not deleted."
            )
        );
        let url = "https://x/pull/1";
        let open = event(1, audit(Some(url), Some("origin/pizza/J")));
        let report = cancel_report(std::slice::from_ref(&open)).unwrap_or_default();
        assert!(report.contains("https://x/pull/1 stays open"), "{report}");
        let merged = event(2, EventPayload::PrMerged { pr_url: url.into() });
        let report = cancel_report(&[open, merged]).unwrap_or_default();
        assert!(report.contains("was already merged"), "{report}");
    }

    #[test]
    fn pull_requests_dedupe_by_url_and_follow_the_latest_state() {
        let payloads = [
            audit(Some("https://x/pull/1"), Some("pd/j1")),
            EventPayload::PrNotMerged {
                pr_url: Some("https://x/pull/1".into()),
                reason: "checks failing: build".into(),
            },
            EventPayload::ArtifactRecorded {
                kind: "ci-failure".into(),
                path: "p".into(),
                sha256: "ab".into(),
            },
            audit(Some("https://x/pull/1"), Some("pd/j1")),
            EventPayload::PrMerged {
                pr_url: "https://x/pull/1".into(),
            },
            audit(Some("https://x/pull/2"), Some("pd/j1-b")),
            EventPayload::PrNotMerged {
                pr_url: Some("https://x/pull/2".into()),
                reason: "policy forbids merging".into(),
            },
            audit(None, Some("pd/none")),
        ];
        let events: Vec<Event> = payloads
            .into_iter()
            .enumerate()
            .map(|(i, p)| event(i as u64 + 1, p))
            .collect();
        let prs = pull_requests(&events);
        assert_eq!(prs.len(), 2);
        assert_eq!(prs[0].url, "https://x/pull/1");
        assert_eq!(prs[0].state, PrState::Merged);
        assert_eq!(prs[0].reason, None);
        assert_eq!(prs[0].branch.as_deref(), Some("pd/j1"));
        assert!(prs[0].ci_red);
        assert_eq!(prs[1].state, PrState::NotMerged);
        assert_eq!(prs[1].reason.as_deref(), Some("policy forbids merging"));
        assert!(!prs[1].ci_red);
    }

    #[test]
    fn a_pull_request_with_no_outcome_yet_is_open() {
        let events = [event(1, audit(Some("https://x/pull/3"), None))];
        let prs = pull_requests(&events);
        assert_eq!(prs.len(), 1);
        assert_eq!(prs[0].state, PrState::Open);
        assert!(pull_requests(&[]).is_empty());
        let detail = job_detail(job("j1", JobState::Running), &[(1, events[0].clone())], &[]);
        assert_eq!(detail.pull_requests, prs);
    }
}
