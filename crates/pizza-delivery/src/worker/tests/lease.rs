//! Lease fencing and renewal.
//!
//! Scenario model (A and B are two holders of the same job's stage):
//!
//! | # | scenario                                               | expected                                          |
//! |---|--------------------------------------------------------|---------------------------------------------------|
//! | 1 | A claims, lease expires, B claims; A appends an event  | rejected or ignored (A is fenced out)             |
//! | 2 | same; A records success for the old stage              | rejected or ignored, job state unchanged          |
//! | 3 | A's stale release, and a non-holder release            | the live lease stays held by its real holder      |
//! | 4 | stage outlives the lease TTL, heartbeat running        | lease renewed, never reaped while holder lives    |
//! | 5 | heartbeat after the lease expired and was reaped       | must not revive the lease                         |
//! | 6 | retries exhausted (job failed), old holder reports     | no events after the failure, job stays failed     |
//! | 7 | two daemons race claim_stage on one queued stage       | exactly one wins                                  |
//! | 8 | holder's heartbeat stalls, lease reaped, agent returns | the late run must not append to the failed job    |
//!
//! Production numbers (server.rs / config.rs): lease TTL 30 000 ms
//! (`PIZZA_DELIVERY_LEASE_TTL_MS`), heartbeat every TTL/3 = 10 000 ms, and the
//! heartbeat thread only runs while `agent.run` is in progress (stage.rs).

use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::Command;
use std::sync::mpsc::{channel, Receiver, Sender};

use pizza_delivery_core::event::Actor;
use pizza_delivery_core::ClaimRequest;

use super::*;

fn claim(rig: &Rig, holder: &str, tag: &str) -> Result<Option<Claimed>> {
    let request = ClaimRequest {
        holder: holder.into(),
        now_ms: rig.env.now.load(Ordering::SeqCst),
        ttl_ms: rig.config.lease_ttl_ms,
        stage_id: format!("S-{tag}"),
        event_ids: [format!("EP-{tag}"), format!("EC-{tag}")],
        require_triage: false,
        started_only: false,
        agent: "claude".into(),
        caps: Caps::default(),
    };
    rig.with_store(|s| s.claim_stage(request))
}

fn advance(rig: &Rig, ms: i64) {
    rig.env.now.fetch_add(ms, Ordering::SeqCst);
}

fn event(tag: &str, stage: &str, payload: EventPayload) -> NewEvent {
    NewEvent {
        id: format!("T-{tag}"),
        job_id: JobId::new("J1"),
        stage_id: Some(stage.to_owned()),
        ts_ms: 0,
        actor: Actor::Daemon,
        payload,
    }
}

fn live_leases(rig: &Rig) -> Result<usize> {
    rig.with_store(|s| s.expired_leases(i64::MAX))
        .map(|l| l.len())
}

/// A claimed, expired and reaped, B holds the retried attempt.
fn a_fenced_out_b_holds(rig: &Rig) -> Result<(Claimed, Claimed)> {
    let a = claim(rig, "A", "a")?.ok_or_else(|| anyhow!("A got no claim"))?;
    advance(rig, rig.config.lease_ttl_ms + 1);
    rig.worker().reap()?;
    let b = claim(rig, "B", "b")?.ok_or_else(|| anyhow!("B got no claim"))?;
    assert_eq!(b.attempt, a.attempt + 1);
    Ok((a, b))
}

fn count(rig: &Rig, kind: &str) -> Result<usize> {
    Ok(rig.kinds()?.iter().filter(|k| **k == kind).count())
}

// Stage events carry no holder, so the store cannot tell A's from B's; the
// fence is where the verdict is settled, which knows the holder.
#[test]
fn a_stale_holder_cannot_settle_the_stage_after_b_claimed() -> Result<()> {
    let rig = Rig::new(vec![])?;
    let (a, _b) = a_fenced_out_b_holds(&rig)?;
    let before = rig.timeline()?.len();

    for verdict in [
        Verdict::Succeeded,
        Verdict::Park {
            until_ms: 1,
            reason: "late".into(),
        },
        Verdict::Fail("late".into()),
    ] {
        rig.worker()
            .settle(&JobId::new("J1"), &a.stage_id, verdict, Some("A"))?;
    }

    assert_eq!(
        rig.timeline()?.len(),
        before,
        "verdicts from the expired holder A must be dropped: {:?}",
        rig.kinds()?
    );
    assert_eq!(live_leases(&rig)?, 1, "B must still hold the lease");
    Ok(())
}

#[test]
fn a_stale_release_does_not_drop_the_new_holders_lease() -> Result<()> {
    let rig = Rig::new(vec![])?;
    let (a, _b) = a_fenced_out_b_holds(&rig)?;
    assert_eq!(live_leases(&rig)?, 1);

    let _ = rig.with_store(|s| {
        s.append_event(event(
            "rel",
            &a.stage_id,
            EventPayload::LeaseReleased { holder: "A".into() },
        ))
    });

    assert_eq!(live_leases(&rig)?, 1, "B must still hold the lease");
    Ok(())
}

#[test]
fn a_non_holder_cannot_release_a_live_lease() -> Result<()> {
    let rig = Rig::new(vec![])?;
    let a = claim(&rig, "A", "a")?.ok_or_else(|| anyhow!("no claim"))?;

    let _ = rig.with_store(|s| {
        s.append_event(event(
            "rel",
            &a.stage_id,
            EventPayload::LeaseReleased { holder: "B".into() },
        ))
    });

    assert_eq!(
        live_leases(&rig)?,
        1,
        "release by non-holder B must not free A's lease"
    );
    Ok(())
}

#[test]
fn a_heartbeat_after_the_lease_was_reaped_does_not_revive_it() -> Result<()> {
    let rig = Rig::new(vec![])?;
    let a = claim(&rig, "A", "a")?.ok_or_else(|| anyhow!("no claim"))?;
    advance(&rig, rig.config.lease_ttl_ms + 1);
    rig.worker().reap()?;
    assert_eq!(live_leases(&rig)?, 0);

    rig.with_store(|s| s.heartbeat(&a.stage_id, "A", i64::MAX))?;

    assert_eq!(live_leases(&rig)?, 0);
    Ok(())
}

#[test]
fn an_unrenewed_lease_is_reaped_exactly_once() -> Result<()> {
    let rig = Rig::new(vec![])?;
    claim(&rig, "A", "a")?.ok_or_else(|| anyhow!("no claim"))?;
    advance(&rig, rig.config.lease_ttl_ms + 1);

    rig.worker().reap()?;
    rig.worker().reap()?;

    assert_eq!(count(&rig, "lease-expired")?, 1);
    Ok(())
}

#[test]
fn retries_exhausted_then_late_events_from_the_old_holder_are_dropped() -> Result<()> {
    let rig = Rig::new(vec![])?;
    let a = claim(&rig, "A", "a")?.ok_or_else(|| anyhow!("no claim"))?;
    advance(&rig, rig.config.lease_ttl_ms + 1);
    rig.worker().reap()?;
    claim(&rig, "B", "b")?.ok_or_else(|| anyhow!("no second claim"))?;
    advance(&rig, rig.config.lease_ttl_ms + 1);
    rig.worker().reap()?;
    assert_eq!(rig.job_state()?, JobState::Failed);
    let before = rig.timeline()?.len();

    let _ = rig.with_store(|s| {
        s.append_event(event(
            "late",
            &a.stage_id,
            EventPayload::AgentFellBack {
                agent: "claude".into(),
                reason: "late".into(),
            },
        ))
    });
    let _ = rig.worker().settle(
        &JobId::new("J1"),
        &a.stage_id,
        Verdict::Succeeded,
        Some("A"),
    );

    assert_eq!(rig.job_state()?, JobState::Failed);
    assert_eq!(rig.timeline()?.len(), before, "{:?}", rig.kinds()?);
    Ok(())
}

#[test]
fn two_daemons_racing_claim_stage_do_not_both_win() -> Result<()> {
    for round in 0..20 {
        let dir = tempfile::TempDir::new()?;
        let db = dir.path().join("l.db");
        let mut first = SqliteStore::open(&db)?;
        let mut second = SqliteStore::open(&db)?;
        first.enqueue_job(NewJob {
            id: JobId::new("J1"),
            event_id: "E0".into(),
            prompt: "p".into(),
            repo: Some("/r".into()),
            priority: Priority::Normal,
            follow_up: None,
            options: None,
            submitted_at_ms: 0,
        })?;
        let request = |holder: &str| ClaimRequest {
            holder: holder.into(),
            now_ms: 100,
            ttl_ms: 1000,
            stage_id: format!("S-{holder}"),
            event_ids: [format!("EP-{holder}"), format!("EC-{holder}")],
            require_triage: false,
            started_only: false,
            agent: "claude".into(),
            caps: Caps::default(),
        };
        let barrier = std::sync::Barrier::new(2);
        let (one, two) = std::thread::scope(|scope| {
            let a = scope.spawn(|| {
                barrier.wait();
                first.claim_stage(request("A"))
            });
            let b = scope.spawn(|| {
                barrier.wait();
                second.claim_stage(request("B"))
            });
            (a.join(), b.join())
        });
        let results = [one, two]
            .into_iter()
            .map(|r| {
                r.map_err(|_| anyhow!("claim thread panicked"))?
                    .map_err(anyhow::Error::from)
            })
            .collect::<Result<Vec<_>>>()?;
        let won = results.iter().filter(|w| w.is_some()).count();
        assert_eq!(
            won, 1,
            "round {round}: {won} daemons claimed the same stage"
        );
        assert_eq!(first.expired_leases(i64::MAX)?.len(), 1, "round {round}");
    }
    Ok(())
}

/// An agent that parks inside `run` until released, standing in for a long
/// stage; `started` fires once the stage is inside the agent.
struct Parked {
    inner: FakeAgent,
    started: Mutex<Sender<()>>,
    release: Mutex<Receiver<()>>,
}

impl Agent for Parked {
    fn run(&self, inv: &Invocation, on_spawn: &mut dyn FnMut(u32)) -> Result<AgentOutput> {
        acquire(&self.started, "started")?.send(())?;
        acquire(&self.release, "release")?.recv()?;
        self.inner.run(inv, on_spawn)
    }
}

fn parked(rig: &mut Rig) -> (Receiver<()>, Sender<()>) {
    parked_with(rig, vec![good(), good()])
}

fn parked_with(rig: &mut Rig, scripts: Vec<Script>) -> (Receiver<()>, Sender<()>) {
    let (started_tx, started_rx) = channel();
    let (release_tx, release_rx) = channel();
    let inner = FakeAgent {
        tag: "claude".into(),
        scripts: Mutex::new(scripts.into()),
        egress: Arc::clone(&rig.egress),
        prompts: Arc::clone(&rig.prompts),
    };
    rig.fleet = Fleet::new(vec![(
        "claude".to_owned(),
        AdapterKind::Claude,
        Box::new(Parked {
            inner,
            started: Mutex::new(started_tx),
            release: Mutex::new(release_rx),
        }) as Box<dyn Agent>,
    )]);
    (started_rx, release_tx)
}

#[test]
fn a_stage_longer_than_the_lease_keeps_its_lease_while_the_heartbeat_runs() -> Result<()> {
    let mut rig = Rig::new(vec![])?;
    let (started, release) = parked(&mut rig);
    let ttl = rig.config.lease_ttl_ms;

    std::thread::scope(|scope| -> Result<()> {
        let run = scope.spawn(|| rig.worker().run_once());
        started.recv()?;
        // Five lease lifetimes pass; the 100 ms heartbeat must keep up.
        for _ in 0..10 {
            advance(&rig, ttl / 2);
            std::thread::sleep(Duration::from_millis(250));
            rig.worker().reap()?;
            assert_eq!(
                count(&rig, "lease-expired")?,
                0,
                "lease expired under a live holder"
            );
        }
        release.send(())?;
        run.join().map_err(|_| anyhow!("worker panicked"))??;
        Ok(())
    })?;

    assert_eq!(count(&rig, "lease-expired")?, 0);
    Ok(())
}

#[test]
fn a_run_whose_lease_was_reaped_cannot_write_to_the_failed_job() -> Result<()> {
    let mut rig = Rig::new(vec![])?;
    // The heartbeat never fires, as if the holder were wedged or its renewal failed.
    rig.config.heartbeat_ms = 3_600_000;
    let (started, release) = parked(&mut rig);
    let ttl = rig.config.lease_ttl_ms;

    std::thread::scope(|scope| -> Result<()> {
        let run = scope.spawn(|| rig.worker().run_once());
        started.recv()?;
        advance(&rig, ttl + 1);
        rig.worker().reap()?;
        claim(&rig, "B", "b")?.ok_or_else(|| anyhow!("B got no claim"))?;
        advance(&rig, ttl + 1);
        rig.worker().reap()?;
        assert_eq!(rig.job_state()?, JobState::Failed);
        let frozen = rig.timeline()?.len();

        release.send(())?;
        let _ = run.join().map_err(|_| anyhow!("worker panicked"))?;

        assert_eq!(rig.job_state()?, JobState::Failed);
        assert_eq!(
            rig.timeline()?.len(),
            frozen,
            "stale run appended after the job failed: {:?}",
            rig.kinds()?
        );
        Ok(())
    })
}

/// An agent that runs a real process in its own group, as the real adapters
/// do, and reports the signal that ended it.
struct Sleeper {
    spawned: Mutex<Sender<()>>,
    go: Mutex<Receiver<()>>,
    ended: Mutex<Sender<Option<i32>>>,
}

impl Agent for Sleeper {
    fn run(&self, _: &Invocation, on_spawn: &mut dyn FnMut(u32)) -> Result<AgentOutput> {
        acquire(&self.spawned, "spawned")?.send(())?;
        acquire(&self.go, "go")?.recv()?;
        let mut child = Command::new("sleep").arg("5").process_group(0).spawn()?;
        on_spawn(child.id());
        let status = child.wait()?;
        acquire(&self.ended, "ended")?.send(status.signal())?;
        Err(anyhow!("agent stopped"))
    }
}

/// Runs one claim whose lease another reaper drops, before or after the agent
/// process exists, and returns the signal that ended the process.
fn signal_after_losing_the_lease(heartbeat_ms: u64, before_spawn: bool) -> Result<Option<i32>> {
    let mut rig = Rig::new(vec![])?;
    rig.config.heartbeat_ms = heartbeat_ms;
    let (spawned_tx, spawned) = channel();
    let (go, go_rx) = channel();
    let (ended_tx, ended) = channel();
    rig.fleet = Fleet::new(vec![(
        "claude".to_owned(),
        AdapterKind::Claude,
        Box::new(Sleeper {
            spawned: Mutex::new(spawned_tx),
            go: Mutex::new(go_rx),
            ended: Mutex::new(ended_tx),
        }) as Box<dyn Agent>,
    )]);

    std::thread::scope(|scope| -> Result<Option<i32>> {
        let run = scope.spawn(|| rig.worker().run_once());
        spawned.recv()?;
        if !before_spawn {
            go.send(())?;
            std::thread::sleep(Duration::from_millis(200));
        }
        let lease = rig
            .with_store(|s| s.lease_of_job(&JobId::new("J1")))?
            .ok_or_else(|| anyhow!("no lease"))?;
        let gone = EventPayload::LeaseExpired {
            holder: lease.holder,
        };
        rig.with_store(|s| s.append_event(event("gone", &lease.stage_id, gone)))?;
        if before_spawn {
            go.send(())?;
        }
        let signal = ended.recv()?;
        run.join().map_err(|_| anyhow!("worker panicked"))??;
        Ok(signal)
    })
}

#[test]
fn an_agent_whose_lease_is_gone_is_stopped_by_the_heartbeat() -> Result<()> {
    assert_eq!(signal_after_losing_the_lease(50, false)?, Some(9));
    Ok(())
}

#[test]
fn an_agent_spawned_after_its_lease_is_gone_is_stopped_at_once() -> Result<()> {
    assert_eq!(signal_after_losing_the_lease(3_600_000, true)?, Some(9));
    Ok(())
}

#[test]
fn a_first_attempt_cannot_settle_append_or_release_for_the_second_under_one_daemon() -> Result<()> {
    let mut rig = Rig::new(vec![])?;
    rig.config.heartbeat_ms = 3_600_000;
    let (started, release) = parked(&mut rig);
    let ttl = rig.config.lease_ttl_ms;

    std::thread::scope(|scope| -> Result<()> {
        // Owned here so a failed assertion drops it and frees the parked agents.
        let release = release;
        let first = scope.spawn(|| rig.worker().run_once());
        started.recv()?;
        advance(&rig, ttl + 1);
        rig.worker().reap()?;
        let second = scope.spawn(|| rig.worker().run_once());
        started.recv()?;
        let before = rig.timeline()?.len();

        release.send(())?;
        first.join().map_err(|_| anyhow!("worker panicked"))??;
        assert_eq!(rig.timeline()?.len(), before, "the first attempt wrote");
        assert_eq!(live_leases(&rig)?, 1);

        release.send(())?;
        second.join().map_err(|_| anyhow!("worker panicked"))??;
        assert_eq!(count(&rig, "stage-succeeded")?, 1);
        Ok(())
    })
}

/// Holds a worker between requeueing its stage and releasing its lease, the
/// only place it asks for an id after `stage-retried` is in the ledger.
struct RetryGap<'a> {
    rig: &'a Rig,
    reached: Mutex<Sender<()>>,
    resume: Mutex<Receiver<()>>,
    passed: AtomicBool,
}

impl Env for RetryGap<'_> {
    fn now_ms(&self) -> i64 {
        self.rig.env.now_ms()
    }

    fn new_ulid(&self) -> String {
        let requeued = self.rig.store.try_lock().is_ok_and(|store| {
            store.read_timeline(&JobId::new("J1")).is_ok_and(|events| {
                events
                    .iter()
                    .any(|e| matches!(e.payload, EventPayload::StageRetried { .. }))
            })
        });
        if requeued && !self.passed.swap(true, Ordering::SeqCst) {
            // A closed channel means the test already failed: carry on.
            let _ = self.reached.lock().map(|tx| tx.send(()));
            let _ = self.resume.lock().map(|rx| rx.recv());
        }
        self.rig.env.new_ulid()
    }
}

#[test]
fn a_release_with_an_old_token_leaves_the_new_lease_untouched() -> Result<()> {
    let mut rig = Rig::new(vec![])?;
    rig.config.heartbeat_ms = 3_600_000;
    let (started, release) = parked_with(&mut rig, vec![bad_handoff(), good()]);
    let (reached_tx, reached) = channel();
    let (resume, resume_rx) = channel();
    let gap = RetryGap {
        rig: &rig,
        reached: Mutex::new(reached_tx),
        resume: Mutex::new(resume_rx),
        passed: AtomicBool::new(false),
    };
    let holder_of_job = || -> Result<Option<String>> {
        let lease = rig.with_store(|s| s.lease_of_job(&JobId::new("J1")))?;
        Ok(lease.map(|l| l.holder))
    };

    std::thread::scope(|scope| -> Result<()> {
        // Owned here so a failed assertion drops them and frees the threads.
        let (release, resume) = (release, resume);
        let first = scope.spawn(|| {
            let worker = Worker {
                env: &gap,
                ..rig.worker()
            };
            worker.run_once()
        });
        started.recv()?;
        release.send(())?;
        reached.recv()?;
        let second = scope.spawn(|| rig.worker().run_once());
        started.recv()?;
        let new_lease = holder_of_job()?;
        assert!(new_lease.is_some());

        resume.send(())?;
        first.join().map_err(|_| anyhow!("worker panicked"))??;
        assert_eq!(holder_of_job()?, new_lease);

        release.send(())?;
        second.join().map_err(|_| anyhow!("worker panicked"))??;
        assert_eq!(count(&rig, "stage-succeeded")?, 1);
        Ok(())
    })
}

/// Runs `then` once, the first time the clock or an id is asked for after the
/// ledger holds an event of kind `after`.
struct Gap<'a> {
    rig: &'a Rig,
    after: &'static str,
    then: &'a (dyn Fn(&Rig) + Sync),
    passed: AtomicBool,
}

impl<'a> Gap<'a> {
    fn new(rig: &'a Rig, after: &'static str, then: &'a (dyn Fn(&Rig) + Sync)) -> Self {
        let passed = AtomicBool::new(false);
        Gap {
            rig,
            after,
            then,
            passed,
        }
    }

    fn pass(&self) {
        let reached = self.rig.store.try_lock().is_ok_and(|store| {
            store
                .read_timeline(&JobId::new("J1"))
                .is_ok_and(|events| events.iter().any(|e| e.payload.kind() == self.after))
        });
        if reached && !self.passed.swap(true, Ordering::SeqCst) {
            (self.then)(self.rig);
        }
    }
}

impl Env for Gap<'_> {
    fn now_ms(&self) -> i64 {
        self.pass();
        self.rig.env.now_ms()
    }

    fn new_ulid(&self) -> String {
        self.pass();
        self.rig.env.new_ulid()
    }
}

fn expire_and_reap(rig: &Rig) {
    advance(rig, rig.config.lease_ttl_ms + 1);
    let reaped = rig.worker().reap();
    assert!(reaped.is_ok(), "reap: {reaped:?}");
}

/// Runs the job until it is finished, reaping the lease right after the first
/// event of kind `settled`, while the claim that wrote it is still working.
fn run_reaped_after(rig: &Rig, settled: &'static str) -> Result<()> {
    let gap = Gap::new(rig, settled, &expire_and_reap);
    for _ in 0..10 {
        Worker {
            env: &gap,
            ..rig.worker()
        }
        .run_once()?;
        if gap.passed.load(Ordering::SeqCst) {
            break;
        }
    }
    assert!(gap.passed.load(Ordering::SeqCst), "never reached {settled}");
    Ok(())
}

#[test]
fn a_lease_reaped_after_the_last_stage_succeeded_still_completes_the_job() -> Result<()> {
    let mut control = Rig::new(vec![good()])?;
    control.config.heartbeat_ms = 3_600_000;
    control.worker().run_once()?;
    let mut rig = Rig::new(vec![good()])?;
    rig.config.heartbeat_ms = 3_600_000;

    run_reaped_after(&rig, "stage-succeeded")?;

    assert_eq!(rig.job_state()?, JobState::Completed);
    let kinds = rig.kinds()?;
    assert!(kinds.contains(&"lease-expired"), "{kinds:?}");
    // Nothing the undisturbed run records about shipping is lost.
    for kind in control.kinds()? {
        assert!(
            kind == "lease-released" || kinds.contains(&kind),
            "{kind} is missing from {kinds:?}"
        );
    }
    Ok(())
}

#[test]
fn a_lease_reaped_after_the_stage_failed_still_fails_the_job() -> Result<()> {
    let mut rig = Rig::new((0..10).map(|_| bad_handoff()).collect())?;
    rig.config.heartbeat_ms = 3_600_000;

    run_reaped_after(&rig, "stage-failed")?;

    assert_eq!(rig.job_state()?, JobState::Failed);
    assert_eq!(live_leases(&rig)?, 0);
    Ok(())
}

#[test]
fn a_settled_claim_cannot_finish_the_job_once_a_newer_claim_exists() -> Result<()> {
    let rig = Rig::new(vec![])?;
    // Two stages, so a newer claim is possible after the first succeeded.
    plan_of(&rig, &["implement", "review"])?;
    let a = claim(&rig, "A", "a")?.ok_or_else(|| anyhow!("A got no claim"))?;
    let write = |holder: &str, tag: &str, stage: &str, payload| {
        rig.with_store(|s| s.append_claimed(holder, event(tag, stage, payload)))
    };
    write("A", "ok-a", &a.stage_id, EventPayload::StageSucceeded {})?;
    advance(&rig, rig.config.lease_ttl_ms + 1);
    rig.worker().reap()?;
    let needs_human = || EventPayload::JobNeedsHuman {
        reason: "late".into(),
    };

    let b = claim(&rig, "B", "b")?.ok_or_else(|| anyhow!("B got no claim"))?;
    assert!(write("A", "late-1", &a.stage_id, needs_human()).is_err());

    // Also once the newer claim has finished and holds no lease.
    write("B", "ok-b", &b.stage_id, EventPayload::StageSucceeded {})?;
    let released = EventPayload::LeaseReleased { holder: "B".into() };
    write("B", "rel-b", &b.stage_id, released)?;
    assert_eq!(live_leases(&rig)?, 0);
    assert!(write("A", "late-2", &a.stage_id, needs_human()).is_err());
    assert_ne!(rig.job_state()?, JobState::NeedsHuman);
    Ok(())
}

#[test]
fn a_claim_reaped_before_its_stage_ended_cannot_finish_the_job() -> Result<()> {
    let rig = Rig::new(vec![])?;
    let a = claim(&rig, "A", "a")?.ok_or_else(|| anyhow!("A got no claim"))?;
    let started = event(
        "start",
        &a.stage_id,
        EventPayload::StageStarted { attempt: 1 },
    );
    rig.with_store(|s| s.append_claimed("A", started))?;
    advance(&rig, rig.config.lease_ttl_ms + 1);
    rig.worker().reap()?;

    let late = EventPayload::JobNeedsHuman {
        reason: "late".into(),
    };
    let written = rig.with_store(|s| s.append_claimed("A", event("late", &a.stage_id, late)));

    assert!(written.is_err(), "{written:?}");
    assert_ne!(rig.job_state()?, JobState::NeedsHuman);
    Ok(())
}

#[test]
fn reap_leaves_a_lease_renewed_after_it_was_listed_as_expired() -> Result<()> {
    let rig = Rig::new(vec![])?;
    let a = claim(&rig, "A", "a")?.ok_or_else(|| anyhow!("A got no claim"))?;
    advance(&rig, rig.config.lease_ttl_ms + 1);
    // The heartbeat lands between reap's listing and its write.
    let renew = |rig: &Rig| {
        let renewed = rig.with_store(|s| s.heartbeat(&a.stage_id, "A", i64::MAX - 1));
        assert!(matches!(renewed, Ok(true)), "{renewed:?}");
    };
    let gap = Gap::new(&rig, "stage-claimed", &renew);

    Worker {
        env: &Skip {
            inner: &gap,
            calls: AtomicBool::new(false),
        },
        ..rig.worker()
    }
    .reap()?;

    assert_eq!(live_leases(&rig)?, 1);
    assert!(!rig.kinds()?.contains(&"lease-expired"));
    assert!(!rig.kinds()?.contains(&"stage-retried"));
    Ok(())
}

/// Lets reap's first clock reading, the one it lists leases with, pass through.
struct Skip<'a, 'b> {
    inner: &'b Gap<'a>,
    calls: AtomicBool,
}

impl Env for Skip<'_, '_> {
    fn now_ms(&self) -> i64 {
        if !self.calls.swap(true, Ordering::SeqCst) {
            return self.inner.rig.env.now_ms();
        }
        self.inner.now_ms()
    }

    fn new_ulid(&self) -> String {
        self.inner.new_ulid()
    }
}

#[test]
fn a_run_whose_lease_is_gone_leaves_the_handoff_file_alone() -> Result<()> {
    let mut rig = Rig::new(vec![good()])?;
    rig.config.heartbeat_ms = 3_600_000;
    let written = Mutex::new(None);
    // The lease goes before the agent starts, and a newer attempt's handoff
    // is at the shared path.
    let take_over = |rig: &Rig| {
        expire_and_reap(rig);
        let jobs = rig.config.data_dir.join("jobs");
        let path = find_stage_dir(&jobs).map(|dir| dir.join("handoff.md"));
        if let Some(path) = path {
            assert!(std::fs::write(&path, "newer").is_ok());
            if let Ok(mut slot) = written.lock() {
                *slot = Some(path);
            }
        }
    };
    let gap = Gap::new(&rig, "stage-started", &take_over);

    Worker {
        env: &gap,
        ..rig.worker()
    }
    .run_once()?;

    let path = written.lock().ok().and_then(|p| p.clone());
    let path = path.ok_or_else(|| anyhow!("no stage directory"))?;
    assert_eq!(std::fs::read_to_string(path)?, "newer");
    assert!(!rig.kinds()?.contains(&"agent-invoked"));
    Ok(())
}

/// The first directory under `jobs/<job>/stages`.
fn find_stage_dir(jobs: &std::path::Path) -> Option<std::path::PathBuf> {
    let stages = jobs.join("J1").join("stages");
    Some(std::fs::read_dir(stages).ok()?.next()?.ok()?.path())
}

#[test]
fn reap_requeues_the_stage_even_when_the_interruption_note_cannot_be_written() -> Result<()> {
    let rig = Rig::new(vec![])?;
    claim(&rig, "A", "a")?.ok_or_else(|| anyhow!("A got no claim"))?;
    // A file where the stage directories go.
    std::fs::create_dir_all(&rig.config.data_dir)?;
    std::fs::write(rig.config.data_dir.join("jobs"), "")?;
    advance(&rig, rig.config.lease_ttl_ms + 1);

    let _ = rig.worker().reap();

    assert_eq!(rig.job_state()?, JobState::Queued);
    Ok(())
}
