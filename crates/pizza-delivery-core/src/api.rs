use serde::{Deserialize, Serialize};

use crate::context::SourceUse;
use crate::event::Event;
use crate::exit::ExitCode;
use crate::filter::{ArtifactFilter, ArtifactItem, EventFilter, InboxFilter};
use crate::id::JobId;
use crate::inbox::InboxEntry;
use crate::insights::Insights;
use crate::job::JobState;
use crate::quota::QuotaView;
use crate::schedule::Priority;
use crate::stage::StageView;
use crate::suppress::Rule;
use crate::triage::{Outcome, TriageOptions};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum Request {
    /// Which daemon is running. One too old to know the question cannot read a
    /// backfilled ledger either.
    Version,
    Submit {
        prompt: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        repo: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        priority: Option<Priority>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        options: Option<TriageOptions>,
    },
    Cancel {
        job: String,
    },
    Triage {
        prompt: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        repo: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        options: Option<TriageOptions>,
    },
    Status {
        job: Option<String>,
    },
    Quota,
    Inbox {
        #[serde(default)]
        all: bool,
        #[serde(default)]
        filter: InboxFilter,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        query: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<usize>,
    },
    Events {
        #[serde(default)]
        filter: EventFilter,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        query: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<usize>,
    },
    Artifacts {
        #[serde(default)]
        filter: ArtifactFilter,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        query: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<usize>,
    },
    InboxShow {
        entry: String,
    },
    Dismiss {
        entries: Vec<String>,
    },
    Reply {
        targets: Vec<String>,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        priority: Option<Priority>,
    },
    Insights,
    Suppressions,
    Unsuppress {
        rule: String,
    },
    Stop,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct JobView {
    pub id: JobId,
    pub short_id: String,
    pub state: JobState,
    pub prompt: String,
    pub submitted_at_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum ErrorKind {
    NotFound,
    Ambiguous,
    Usage,
    Internal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct ApiError {
    pub kind: ErrorKind,
    pub message: String,
    pub matches: Vec<JobId>,
}

impl ApiError {
    pub fn exit_code(&self) -> ExitCode {
        match self.kind {
            ErrorKind::NotFound | ErrorKind::Ambiguous => ExitCode::NotFound,
            ErrorKind::Usage => ExitCode::Usage,
            ErrorKind::Internal => ExitCode::General,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Response {
    Version {
        version: String,
    },
    Submitted {
        id: JobId,
        short_id: String,
    },
    Jobs {
        jobs: Vec<JobView>,
    },
    Job {
        job: JobView,
        stages: Vec<StageView>,
        events: Vec<Event>,
    },
    Quota {
        agents: Vec<QuotaView>,
        now_ms: i64,
    },
    Triaged {
        outcome: Outcome,
        context_sources: Vec<SourceUse>,
    },
    Cancelled {
        id: JobId,
        short_id: String,
    },
    EventItems {
        items: Vec<Event>,
    },
    ArtifactItems {
        items: Vec<ArtifactItem>,
    },
    Inbox {
        entries: Vec<InboxEntry>,
    },
    InboxEntry {
        entry: InboxEntry,
    },
    Dismissed {
        entries: Vec<String>,
    },
    Replied {
        id: JobId,
        short_id: String,
        answered: Vec<String>,
    },
    Insights {
        insights: Insights,
    },
    Suppressions {
        rules: Vec<Rule>,
    },
    Unsuppressed {
        rule: String,
    },
    Stopped,
    Error {
        error: ApiError,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambiguity_and_not_found_both_exit_3() {
        let mk = |kind| ApiError {
            kind,
            message: String::new(),
            matches: vec![],
        };
        assert_eq!(mk(ErrorKind::Ambiguous).exit_code().code(), 3);
        assert_eq!(mk(ErrorKind::NotFound).exit_code().code(), 3);
        assert_eq!(mk(ErrorKind::Usage).exit_code().code(), 2);
        assert_eq!(mk(ErrorKind::Internal).exit_code().code(), 1);
    }

    #[test]
    fn requests_round_trip_as_tagged_json() {
        let req = Request::Status {
            job: Some("@last".into()),
        };
        let text = serde_json::to_string(&req).unwrap_or_default();
        assert_eq!(text, r#"{"op":"status","job":"@last"}"#);
        assert_eq!(serde_json::from_str::<Request>(&text).ok(), Some(req));
    }

    #[test]
    fn filter_requests_and_responses_round_trip_as_tagged_json() {
        let req = Request::Events {
            filter: EventFilter {
                kinds: vec!["stage-failed".into()],
                ..Default::default()
            },
            query: Some("boom".into()),
            limit: Some(5),
        };
        let text = serde_json::to_string(&req).unwrap_or_default();
        assert!(text.starts_with(r#"{"op":"events","filter":{"#), "{text}");
        assert_eq!(serde_json::from_str::<Request>(&text).ok(), Some(req));
        let bare: Result<Request, _> = serde_json::from_str(r#"{"op":"inbox"}"#);
        assert_eq!(
            bare.ok(),
            Some(Request::Inbox {
                all: false,
                filter: InboxFilter::default(),
                query: None,
                limit: None
            })
        );
        let resp = Response::ArtifactItems { items: vec![] };
        let text = serde_json::to_string(&resp).unwrap_or_default();
        assert_eq!(text, r#"{"type":"artifact-items","items":[]}"#);
        assert_eq!(serde_json::from_str::<Response>(&text).ok(), Some(resp));
    }

    #[test]
    fn submit_without_options_deserializes_and_serializes_without_the_key(
    ) -> Result<(), serde_json::Error> {
        let req: Request = serde_json::from_str(r#"{"op":"submit","prompt":"x"}"#)?;
        assert_eq!(
            req,
            Request::Submit {
                prompt: "x".into(),
                repo: None,
                priority: None,
                options: None
            }
        );
        let json = serde_json::to_string(&req)?;
        assert!(!json.contains("options"));
        let triage: Request = serde_json::from_str(r#"{"op":"triage","prompt":"x"}"#)?;
        assert!(matches!(triage, Request::Triage { options: None, .. }));
        Ok(())
    }

    #[test]
    fn submit_options_round_trip() -> Result<(), serde_json::Error> {
        let req = Request::Submit {
            prompt: "x".into(),
            repo: None,
            priority: None,
            options: Some(TriageOptions {
                report_only: true,
                max_stages: Some(3),
                ..Default::default()
            }),
        };
        let back: Request = serde_json::from_str(&serde_json::to_string(&req)?)?;
        assert_eq!(back, req);
        Ok(())
    }
}
