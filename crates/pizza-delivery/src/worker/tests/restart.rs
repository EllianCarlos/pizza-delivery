//! Daemon restart and recovery.
//!
//! Scenario model (what a daemon that (re)starts on an existing ledger must do)
//!
//! | scenario                                  | desired outcome                                              |
//! |-------------------------------------------|--------------------------------------------------------------|
//! | valid lease of a previous run             | left alone: no lease-expired, no retry, slot stays held       |
//! | expired lease, stage running              | lease-expired, stage-retried cause=crash, next claim is       |
//! |                                           | attempt+1, interruption note + WIP commit                     |
//! | parked job, until_ms passed               | claimed again (same attempt number), runs to completion       |
//! | parked job, history has a terminal event  | NOT left as waiting-for-quota: the state stays terminal; a    |
//! | (JobFailed/JobCompleted/JobNeedsHuman)    | late park/retry from a zombie worker must not resurrect it    |
//! | retries exhausted (second crash)          | stage-failed + job-failed "retries exhausted", lease freed    |
//! | job cancelled while running               | expiry yields stage-failed "cancelled", never a retry; the    |
//! |                                           | job stays cancelled and is not claimed again                  |
//! | two daemons, one ledger                   | exactly one claims a stage, even when racing                  |
//! | caps (global/per-agent/per-repo)          | a live lease holds its slot; an expired lease frees it, also  |
//! |                                           | at claim time before any reap pass                            |

use pizza_delivery_core::event::Actor;
use pizza_delivery_core::store::NewEvent;

use super::*;

const TTL: i64 = 1000;

fn request(tag: &str, holder: &str, now_ms: i64, caps: Caps) -> ClaimRequest {
    ClaimRequest {
        holder: holder.into(),
        now_ms,
        ttl_ms: TTL,
        stage_id: format!("S-{tag}"),
        event_ids: [format!("EP-{tag}"), format!("EC-{tag}")],
        require_triage: false,
        started_only: false,
        agent: "claude".into(),
        caps,
    }
}

fn claim(rig: &Rig, tag: &str, now_ms: i64, caps: Caps) -> Result<Option<Claimed>> {
    rig.with_store(|s| s.claim_stage(request(tag, "old-daemon", now_ms, caps)))
}

fn add_job(rig: &Rig, id: &str, repo: &str, at: i64) -> Result<()> {
    rig.with_store(|s| {
        s.enqueue_job(NewJob {
            id: JobId::new(id),
            event_id: format!("E-{id}"),
            prompt: "p".into(),
            repo: Some(repo.into()),
            priority: Priority::Normal,
            follow_up: None,
            options: None,
            submitted_at_ms: at,
        })
        .map(|_| ())
    })
}

/// Appends an event; a stage event for an already finished job is fenced
/// out by the store, which is the behaviour under test, so it is not an error.
fn push(rig: &Rig, id: &str, stage: Option<&str>, payload: EventPayload) -> Result<()> {
    let appended = rig.with_store(|s| {
        s.append_event(NewEvent {
            id: format!("X-{id}"),
            job_id: JobId::new("J1"),
            stage_id: stage.map(str::to_owned),
            ts_ms: 100,
            actor: Actor::Daemon,
            payload,
        })
        .map(|_| ())
    });
    match appended {
        Err(e) if matches!(e.downcast_ref::<StoreError>(), Some(StoreError::Fenced(_))) => Ok(()),
        other => other,
    }
}

fn attempts_claimed(rig: &Rig) -> Result<Vec<u32>> {
    Ok(rig
        .timeline()?
        .into_iter()
        .filter_map(|e| match e.payload {
            EventPayload::StageClaimed { attempt, .. } => Some(attempt),
            _ => None,
        })
        .collect())
}

fn leases_left(rig: &Rig) -> Result<usize> {
    rig.with_store(|s| s.expired_leases(i64::MAX))
        .map(|l| l.len())
}

fn caps(global: usize, per_agent: usize, per_repo: usize) -> Caps {
    Caps {
        global,
        per_agent,
        per_repo,
    }
}

/// Crashes the stage twice so the job fails with retries exhausted. The stage
/// id of the (single) stage is `S-a`.
fn failed_by_two_crashes(rig: &Rig) -> Result<()> {
    claim(rig, "a", 100, Caps::default())?;
    rig.env.now.store(5_000, Ordering::SeqCst);
    rig.worker().reap()?;
    claim(rig, "b", 5_000, Caps::default())?;
    rig.env.now.store(20_000, Ordering::SeqCst);
    rig.worker().reap()?;
    Ok(())
}

// (a) valid lease

#[test]
fn a_restarted_daemon_leaves_a_still_valid_lease_alone() -> Result<()> {
    let rig = Rig::new(vec![])?;
    claim(&rig, "a", 100, Caps::default())?;
    rig.env.now.store(100 + TTL - 1, Ordering::SeqCst);

    rig.worker().reap()?;
    assert!(!rig.worker().run_once()?);

    let kinds = rig.kinds()?;
    assert!(!kinds.contains(&"lease-expired"), "{kinds:?}");
    assert!(!kinds.contains(&"stage-retried"), "{kinds:?}");
    assert_eq!(rig.job_state()?, JobState::Running);
    Ok(())
}

#[test]
fn a_heartbeat_moves_the_expiry_so_the_old_deadline_is_harmless() -> Result<()> {
    let rig = Rig::new(vec![])?;
    claim(&rig, "a", 100, Caps::default())?;
    rig.with_store(|s| s.heartbeat("S-a", "old-daemon", 9_000))?;
    rig.env.now.store(5_000, Ordering::SeqCst);

    rig.worker().reap()?;

    assert!(!rig.kinds()?.contains(&"lease-expired"));
    Ok(())
}

// (b) expired lease, crash retry with attempt counter

#[test]
fn an_expired_running_stage_is_retried_as_a_crash_and_reclaimed_as_the_next_attempt() -> Result<()>
{
    let rig = Rig::new(vec![good()])?;
    claim(&rig, "a", 100, Caps::default())?;
    rig.env.now.store(5_000, Ordering::SeqCst);

    assert!(rig.worker().tick()?);

    assert_eq!(retry_causes(&rig)?, vec![RetryCause::Crash]);
    assert_eq!(attempts_claimed(&rig)?, vec![1, 2]);
    assert_eq!(rig.job_state()?, JobState::Completed);
    let kinds = rig.kinds()?;
    let expired = kinds.iter().position(|k| *k == "lease-expired");
    let retried = kinds.iter().position(|k| *k == "stage-retried");
    assert!(expired < retried, "{kinds:?}");
    Ok(())
}

#[test]
fn a_lease_is_expired_exactly_once_however_often_the_daemon_reaps() -> Result<()> {
    let rig = Rig::new(vec![])?;
    claim(&rig, "a", 100, Caps::default())?;
    rig.env.now.store(5_000, Ordering::SeqCst);

    rig.worker().reap()?;
    rig.worker().reap()?;
    rig.worker().reap()?;

    let n = rig
        .kinds()?
        .iter()
        .filter(|k| **k == "lease-expired")
        .count();
    assert_eq!(n, 1);
    assert_eq!(retry_causes(&rig)?, vec![RetryCause::Crash]);
    Ok(())
}

// (c) parked job resumes

#[test]
fn a_parked_job_whose_reset_passed_is_resumed_by_a_new_daemon() -> Result<()> {
    let rig = Rig::new(vec![good()])?;
    claim(&rig, "a", 100, Caps::default())?;
    push(
        &rig,
        "park",
        Some("S-a"),
        EventPayload::JobParked {
            until_ms: 1_000,
            reason: "quota".into(),
        },
    )?;
    push(
        &rig,
        "rel",
        Some("S-a"),
        EventPayload::LeaseReleased {
            holder: "old-daemon".into(),
        },
    )?;
    rig.env.now.store(999, Ordering::SeqCst);
    assert!(!rig.worker().tick()?);
    assert_eq!(rig.job_state()?, JobState::WaitingForQuota);

    rig.env.now.store(1_000, Ordering::SeqCst);
    assert!(rig.worker().tick()?);

    assert_eq!(rig.job_state()?, JobState::Completed);
    assert_eq!(attempts_claimed(&rig)?, vec![1, 1]);
    Ok(())
}

// (d) parked job with a terminal event in its history

fn terminal_then_park(terminal: EventPayload) -> Result<Rig> {
    let rig = Rig::new(vec![])?;
    claim(&rig, "a", 100, Caps::default())?;
    push(&rig, "term", None, terminal)?;
    push(
        &rig,
        "park",
        Some("S-a"),
        EventPayload::JobParked {
            until_ms: 1_000,
            reason: "quota".into(),
        },
    )?;
    rig.env.now.store(5_000, Ordering::SeqCst);
    Ok(rig)
}

#[test]
fn a_park_after_job_failed_does_not_resurrect_the_job_as_waiting_for_quota() -> Result<()> {
    let rig = terminal_then_park(EventPayload::JobFailed { reason: "x".into() })?;

    rig.worker().tick()?;

    // Desired: a failed job stays failed; it must never sit in the parked
    // list (waiting-for-quota) with nothing able to claim it.
    assert_eq!(rig.job_state()?, JobState::Failed);
    Ok(())
}

#[test]
fn a_park_after_job_completed_does_not_resurrect_the_job() -> Result<()> {
    let rig = terminal_then_park(EventPayload::JobCompleted {})?;

    rig.worker().tick()?;

    assert_eq!(rig.job_state()?, JobState::Completed);
    Ok(())
}

#[test]
fn a_park_after_job_needs_human_does_not_resurrect_the_job() -> Result<()> {
    let rig = terminal_then_park(EventPayload::JobNeedsHuman { reason: "x".into() })?;

    rig.worker().tick()?;

    assert_eq!(rig.job_state()?, JobState::NeedsHuman);
    Ok(())
}

#[test]
fn a_park_after_cancel_keeps_the_job_cancelled() -> Result<()> {
    let rig = terminal_then_park(EventPayload::JobCancelled {})?;

    assert_eq!(rig.job_state()?, JobState::Cancelled);
    Ok(())
}

#[test]
fn a_zombie_worker_that_parks_after_the_job_failed_leaves_the_job_failed() -> Result<()> {
    // Realistic path: the lease expires twice, retries are exhausted and the
    // job fails; the old worker then finishes quota-limited and settles Park.
    let rig = Rig::new(vec![])?;
    failed_by_two_crashes(&rig)?;
    assert_eq!(rig.job_state()?, JobState::Failed);

    rig.worker().settle(
        &JobId::new("J1"),
        "S-a",
        Verdict::Park {
            until_ms: 30_000,
            reason: "quota".into(),
        },
        None,
    )?;

    assert_eq!(rig.job_state()?, JobState::Failed);
    Ok(())
}

#[test]
fn a_zombie_worker_that_retries_after_the_job_failed_leaves_the_job_failed() -> Result<()> {
    let rig = Rig::new(vec![])?;
    failed_by_two_crashes(&rig)?;
    assert_eq!(rig.job_state()?, JobState::Failed);

    rig.worker().settle(
        &JobId::new("J1"),
        "S-a",
        Verdict::Retry(RetryCause::Transient, "late".into()),
        None,
    )?;

    // A failed job flipped to queued is never claimed (next_claim sees the
    // JobFailed) and would sit in the queue forever.
    assert_eq!(rig.job_state()?, JobState::Failed);
    Ok(())
}

// (e) retries exhausted

#[test]
fn a_second_crash_exhausts_retries_and_fails_the_job_with_the_lease_freed() -> Result<()> {
    let rig = Rig::new(vec![])?;

    failed_by_two_crashes(&rig)?;

    assert_eq!(rig.job_state()?, JobState::Failed);
    assert_eq!(retry_causes(&rig)?, vec![RetryCause::Crash]);
    let reasons: Vec<String> = rig
        .timeline()?
        .into_iter()
        .filter_map(|e| match e.payload {
            EventPayload::JobFailed { reason } => Some(reason),
            _ => None,
        })
        .collect();
    assert!(
        reasons.iter().any(|r| r.contains("retries exhausted")),
        "{reasons:?}"
    );
    assert_eq!(attempts_claimed(&rig)?, vec![1, 2]);
    assert_eq!(leases_left(&rig)?, 0);
    Ok(())
}

// (f) cancelled while running

#[test]
fn a_job_cancelled_while_running_is_not_retried_when_its_lease_expires() -> Result<()> {
    let rig = Rig::new(vec![good()])?;
    claim(&rig, "a", 100, Caps::default())?;
    push(&rig, "cancel", None, EventPayload::JobCancelled {})?;
    rig.env.now.store(5_000, Ordering::SeqCst);

    assert!(!rig.worker().tick()?);

    assert_eq!(rig.job_state()?, JobState::Cancelled);
    assert_eq!(retry_causes(&rig)?, vec![]);
    assert_eq!(attempts_claimed(&rig)?, vec![1]);
    assert_eq!(leases_left(&rig)?, 0);
    let failed = rig.timeline()?.into_iter().any(
        |e| matches!(e.payload, EventPayload::StageFailed { ref reason } if reason == "cancelled"),
    );
    assert!(failed);
    Ok(())
}

#[test]
fn a_cancelled_parked_job_is_not_resumed_when_its_reset_passes() -> Result<()> {
    let rig = Rig::new(vec![good()])?;
    claim(&rig, "a", 100, Caps::default())?;
    push(
        &rig,
        "park",
        Some("S-a"),
        EventPayload::JobParked {
            until_ms: 1_000,
            reason: "quota".into(),
        },
    )?;
    push(&rig, "cancel", None, EventPayload::JobCancelled {})?;
    rig.env.now.store(2_000, Ordering::SeqCst);

    assert!(!rig.worker().tick()?);

    assert_eq!(rig.job_state()?, JobState::Cancelled);
    Ok(())
}

// (g) two daemons sharing one ledger

fn second_daemon(rig: &Rig) -> Result<SqliteStore> {
    Ok(SqliteStore::open(&rig.config.data_dir.join("l.db"))?)
}

#[test]
fn a_second_daemon_cannot_claim_a_stage_the_first_holds() -> Result<()> {
    let rig = Rig::new(vec![])?;
    let mut other = second_daemon(&rig)?;

    assert!(claim(&rig, "a", 100, Caps::default())?.is_some());
    let stolen = other.claim_stage(request("b", "daemon-2", 150, Caps::default()))?;

    assert!(stolen.is_none());
    assert_eq!(attempts_claimed(&rig)?, vec![1]);
    Ok(())
}

#[test]
fn racing_daemons_claim_a_stage_exactly_once() -> Result<()> {
    use std::sync::Barrier;
    for round in 0..40 {
        let rig = Rig::new(vec![])?;
        let path = rig.config.data_dir.join("l.db");
        let barrier = Barrier::new(2);
        std::thread::scope(|scope| {
            for name in ["d1", "d2"] {
                let (path, barrier) = (path.clone(), &barrier);
                scope.spawn(move || {
                    if let Ok(mut store) = SqliteStore::open(&path) {
                        barrier.wait();
                        let _ = store.claim_stage(request(name, name, 100, Caps::default()));
                    }
                });
            }
        });
        let claims = attempts_claimed(&rig)?.len();
        assert_eq!(claims, 1, "round {round}: {claims} StageClaimed events");
    }
    Ok(())
}

#[test]
fn racing_daemons_respect_the_global_cap() -> Result<()> {
    use std::sync::Barrier;
    for round in 0..40 {
        let rig = Rig::new(vec![])?;
        add_job(&rig, "J2", "/src/other", 1)?;
        let path = rig.config.data_dir.join("l.db");
        let barrier = Barrier::new(2);
        std::thread::scope(|scope| {
            for name in ["d1", "d2"] {
                let (path, barrier) = (path.clone(), &barrier);
                scope.spawn(move || {
                    if let Ok(mut store) = SqliteStore::open(&path) {
                        barrier.wait();
                        let _ = store.claim_stage(request(name, name, 100, caps(1, 9, 9)));
                    }
                });
            }
        });
        let held = leases_left(&rig)?;
        assert!(
            held <= 1,
            "round {round}: {held} leases held with global cap 1"
        );
    }
    Ok(())
}

// (h) caps and zombie/expired stages

fn two_jobs() -> Result<Rig> {
    let rig = Rig::new(vec![good(), good()])?;
    add_job(&rig, "J2", "/src/my repo", 1)?;
    Ok(rig)
}

#[test]
fn a_live_lease_holds_its_global_slot() -> Result<()> {
    let rig = two_jobs()?;
    assert!(claim(&rig, "a", 100, caps(1, 9, 9))?.is_some());

    assert!(claim(&rig, "b", 500, caps(1, 9, 9))?.is_none());
    Ok(())
}

#[test]
fn an_expired_lease_frees_the_global_slot_even_before_a_reap_pass() -> Result<()> {
    let rig = two_jobs()?;
    assert!(claim(&rig, "a", 100, caps(1, 9, 9))?.is_some());

    // now is past the lease expiry (100 + TTL); the zombie must not block.
    let next = claim(&rig, "b", 5_000, caps(1, 9, 9))?;

    assert!(
        next.is_some(),
        "an expired lease still holds the global slot"
    );
    Ok(())
}

#[test]
fn an_expired_lease_frees_the_per_agent_slot_even_before_a_reap_pass() -> Result<()> {
    let rig = two_jobs()?;
    assert!(claim(&rig, "a", 100, caps(9, 1, 9))?.is_some());

    let next = claim(&rig, "b", 5_000, caps(9, 1, 9))?;

    assert!(
        next.is_some(),
        "an expired lease still holds the agent slot"
    );
    Ok(())
}

#[test]
fn an_expired_lease_frees_the_per_repo_slot_even_before_a_reap_pass() -> Result<()> {
    let rig = two_jobs()?;
    assert!(claim(&rig, "a", 100, caps(9, 9, 1))?.is_some());

    let next = claim(&rig, "b", 5_000, caps(9, 9, 1))?;

    assert!(next.is_some(), "an expired lease still holds the repo slot");
    Ok(())
}

#[test]
fn the_per_repo_cap_still_lets_another_repo_through_with_a_live_lease() -> Result<()> {
    let rig = Rig::new(vec![])?;
    add_job(&rig, "J2", "/src/other", 1)?;
    assert!(claim(&rig, "a", 100, caps(9, 9, 1))?.is_some());

    let other = claim(&rig, "b", 200, caps(9, 9, 1))?;

    assert_eq!(other.map(|c| c.job.id), Some(JobId::new("J2")));
    Ok(())
}

#[test]
fn the_daemon_loop_frees_a_zombie_slot_by_reaping_before_it_claims() -> Result<()> {
    let mut rig = two_jobs()?;
    rig.config.caps = caps(1, 9, 9);
    claim(&rig, "a", 100, caps(1, 9, 9))?;
    rig.env.now.store(5_000, Ordering::SeqCst);

    // J1's zombie is reaped and retried, then the freed slot is used.
    assert!(rig.worker().tick()?);

    assert_eq!(retry_causes(&rig)?, vec![RetryCause::Crash]);
    assert_eq!(rig.job_state()?, JobState::Completed);
    Ok(())
}
