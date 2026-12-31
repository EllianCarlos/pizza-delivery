use thiserror::Error;

use crate::event::{Actor, Event, EventPayload, FollowUp};
use crate::id::JobId;
use crate::job::Job;
use crate::schedule::{Caps, Priority};
use crate::triage::TriageOptions;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewJob {
    pub id: JobId,
    pub event_id: String,
    pub prompt: String,
    pub repo: Option<String>,
    pub priority: Priority,
    pub follow_up: Option<FollowUp>,
    pub options: Option<TriageOptions>,
    pub submitted_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEvent {
    pub id: String,
    pub job_id: JobId,
    pub stage_id: Option<String>,
    pub ts_ms: i64,
    pub actor: Actor,
    pub payload: EventPayload,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimRequest {
    pub holder: String,
    pub now_ms: i64,
    pub ttl_ms: i64,
    pub stage_id: String,
    pub event_ids: [String; 2],
    pub require_triage: bool,
    /// Leave jobs that have never run waiting (low disk space).
    pub started_only: bool,
    pub agent: String,
    pub caps: Caps,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claimed {
    pub job: Job,
    pub stage_id: String,
    pub n: u32,
    pub name: String,
    pub attempt: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpiredLease {
    pub job_id: JobId,
    pub stage_id: String,
    pub holder: String,
    pub pid: Option<u32>,
    pub pid_start: Option<u64>,
}

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("store failure: {0}")]
    Backend(String),
    /// A write from a stale run: its claim no longer holds a lease (see
    /// [`finishes_own_claim`]), or a stage event arrived after the job had
    /// already finished. Not recorded.
    #[error("event dropped: {0}")]
    Fenced(String),
}

/// Whether the claim of `holder`, its lease gone, may still write `payload`
/// into a job with these events. It may finish what it started: the job-level
/// writes that follow its own stage's result, if it wrote that result while it
/// held the lease and the job has not been claimed since. Stage results and
/// lease events always need the lease.
pub fn finishes_own_claim(events: &[Event], holder: &str, payload: &EventPayload) -> bool {
    use EventPayload as P;
    if matches!(
        payload,
        P::StageClaimed { .. }
            | P::StageSucceeded {}
            | P::StageFailed { .. }
            | P::StageRetried { .. }
            | P::JobParked { .. }
            | P::LeaseExpired { .. }
            | P::LeaseReleased { .. }
    ) {
        return false;
    }
    let claim = |e: &Event| matches!(&e.payload, P::StageClaimed { holder: h, .. } if h == holder);
    let Some(at) = events.iter().position(claim) else {
        return false;
    };
    let (stage, later) = (&events[at].stage_id, &events[at + 1..]);
    if later
        .iter()
        .any(|e| matches!(e.payload, P::StageClaimed { .. }))
    {
        return false;
    }
    later
        .iter()
        // Whatever follows the end of the lease was not written under it.
        .take_while(|e| {
            !matches!(&e.payload, P::LeaseExpired { holder: h } | P::LeaseReleased { holder: h } if h == holder)
        })
        .any(|e| {
            e.stage_id == *stage
                && matches!(e.payload, P::StageSucceeded {} | P::StageFailed { .. })
        })
}

pub trait Store: Send {
    fn enqueue_job(&mut self, job: NewJob) -> Result<Job, StoreError>;
    fn list_jobs(&self) -> Result<Vec<Job>, StoreError>;
    fn read_timeline(&self, job: &JobId) -> Result<Vec<Event>, StoreError>;
    fn read_timeline_cursored(&self, job: &JobId) -> Result<Vec<(u64, Event)>, StoreError>;
    fn head(&self) -> Result<u64, StoreError>;
    fn events_since(&self, after: u64, limit: usize) -> Result<Vec<(u64, Event)>, StoreError>;
    fn quota_events(&self) -> Result<Vec<Event>, StoreError>;
    fn append_event(&mut self, event: NewEvent) -> Result<Event, StoreError>;
    /// Appends for a running claim: only while `holder`, the claim's token,
    /// still holds its lease, or when [`finishes_own_claim`] allows it,
    /// checked in the transaction of the write.
    fn append_claimed(&mut self, holder: &str, event: NewEvent) -> Result<Event, StoreError>;
    fn claim_stage(&mut self, request: ClaimRequest) -> Result<Option<Claimed>, StoreError>;
    /// Extends the lease on a stage, only while `holder` still holds it.
    /// `false` means the lease is gone.
    fn heartbeat(
        &mut self,
        stage_id: &str,
        holder: &str,
        expires_ms: i64,
    ) -> Result<bool, StoreError>;
    /// Records the agent process of a lease, only while `holder` still holds
    /// it. `false` means the lease is gone.
    fn set_lease_process(
        &mut self,
        stage_id: &str,
        holder: &str,
        pid: u32,
        start: u64,
    ) -> Result<bool, StoreError>;
    fn expired_leases(&self, now_ms: i64) -> Result<Vec<ExpiredLease>, StoreError>;
    /// Appends `event`, a `lease-expired`, only if the lease it names is still
    /// held by that holder and still expired at the event's time, checked in
    /// the transaction of the write. Returns the event and the lease it ended.
    fn expire_lease(
        &mut self,
        event: NewEvent,
    ) -> Result<Option<(Event, ExpiredLease)>, StoreError>;
    fn lease_of_job(&self, job: &JobId) -> Result<Option<ExpiredLease>, StoreError>;
}
