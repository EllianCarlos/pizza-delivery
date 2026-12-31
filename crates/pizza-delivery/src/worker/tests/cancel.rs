use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::Command;

use pizza_delivery_core::event::Actor;

use super::lease::{claim, Gap};
use super::merge::{reviewed_rig, run_reviewed};
use super::*;

/// The owner's cancel, written by a second connection as the daemon's request
/// thread would.
fn cancel_on(ledger: PathBuf) -> Box<dyn Fn() + Send + Sync> {
    Box::new(move || {
        let cancel = NewEvent {
            id: "cancel".to_owned(),
            job_id: JobId::new("J1"),
            stage_id: None,
            ts_ms: 0,
            actor: Actor::Human,
            payload: EventPayload::JobCancelled {},
        };
        // A second call for the same id is rejected, so this cancels once.
        let _ = SqliteStore::open(&ledger).and_then(|mut s| s.append_event(cancel));
    })
}

fn cancel_at(rig: &Rig, operation: &'static str) -> Result<()> {
    let ledger = rig._dir.path().join("l.db");
    *acquire(&rig.git.hook, "hook")? = Some((operation, cancel_on(ledger)));
    Ok(())
}

/// What left the machine: pushes, pull requests and merges.
fn effects(rig: &Rig) -> Result<(usize, usize, usize)> {
    Ok((
        acquire(&rig.git.pushes, "pushes")?.len(),
        acquire(&rig.git.prs, "prs")?.len(),
        acquire(&rig.git.merges, "merges")?.len(),
    ))
}

fn assert_ended_cancelled(rig: &Rig) -> Result<()> {
    assert_eq!(rig.job_state()?, JobState::Cancelled);
    assert!(rig
        .with_store(|s| s.lease_of_job(&JobId::new("J1")))?
        .is_none());
    let kinds = rig.kinds()?;
    let after = kinds.iter().skip_while(|k| **k != "job-cancelled");
    for kind in after {
        assert!(
            !matches!(
                *kind,
                "job-completed"
                    | "job-failed"
                    | "job-needs-human"
                    | "stage-retried"
                    | "plan-amended"
                    | "stage-claimed"
                    | "memory-written"
            ),
            "{kind} after cancel: {kinds:?}"
        );
    }
    Ok(())
}

#[test]
fn a_job_cancelled_as_its_last_agent_stage_ends_ships_nothing() -> Result<()> {
    let rig = Rig::new(vec![good()])?;
    plan_of(&rig, &["implement", "ship"])?;
    let cancel = cancel_on(rig._dir.path().join("l.db"));
    let then = move |_: &Rig| cancel();
    let gap = Gap::new(&rig, "agent-finished", &then);
    Worker {
        env: &gap,
        ..rig.worker()
    }
    .tick()?;

    assert_eq!(effects(&rig)?, (0, 0, 0));
    assert_ended_cancelled(&rig)
}

#[test]
fn a_cancel_that_arrives_just_before_the_push_stops_it() -> Result<()> {
    let rig = reviewed_rig()?;
    cancel_at(&rig, "changed_files")?;
    run_reviewed(&rig)?;

    assert_eq!(effects(&rig)?, (0, 0, 0));
    assert_ended_cancelled(&rig)
}

#[test]
fn a_cancel_during_the_push_opens_no_pull_request() -> Result<()> {
    let rig = reviewed_rig()?;
    cancel_at(&rig, "push")?;
    run_reviewed(&rig)?;

    assert_eq!(effects(&rig)?, (1, 0, 0));
    assert_ended_cancelled(&rig)
}

#[test]
fn a_cancel_between_pull_request_and_merge_leaves_it_unmerged() -> Result<()> {
    let rig = reviewed_rig()?;
    cancel_at(&rig, "open_draft_pr")?;
    run_reviewed(&rig)?;

    assert_eq!(effects(&rig)?, (1, 1, 0));
    assert_ended_cancelled(&rig)
}

#[test]
fn a_cancel_as_the_checks_pass_leaves_the_pull_request_unmerged() -> Result<()> {
    let rig = reviewed_rig()?;
    cancel_at(&rig, "merge_readiness")?;
    run_reviewed(&rig)?;

    assert_eq!(effects(&rig)?, (1, 1, 0));
    assert_ended_cancelled(&rig)
}

/// The reasons the ledger gives for not merging, and the notes left in the
/// owner's inbox.
fn told(rig: &Rig) -> Result<(Vec<String>, Vec<String>)> {
    let mut reasons = Vec::new();
    let mut notes = Vec::new();
    for event in rig.timeline()? {
        match event.payload {
            EventPayload::PrNotMerged { reason, .. } => reasons.push(reason),
            EventPayload::FeedbackRecorded { text, .. } if text.starts_with("Cancelled") => {
                notes.push(text)
            }
            _ => {}
        }
    }
    Ok((reasons, notes))
}

#[test]
fn a_cancel_as_the_pull_request_leaves_draft_leaves_it_unmerged() -> Result<()> {
    let rig = reviewed_rig()?;
    cancel_at(&rig, "ready_pr")?;
    run_reviewed(&rig)?;

    assert_eq!(effects(&rig)?, (1, 1, 0));
    assert_ended_cancelled(&rig)
}

#[test]
fn the_owner_is_told_what_a_cancelled_job_had_already_pushed() -> Result<()> {
    let rig = reviewed_rig()?;
    cancel_at(&rig, "push")?;
    run_reviewed(&rig)?;

    let (_, notes) = told(&rig)?;
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("origin/pizza/J1"), "{notes:?}");
    Ok(())
}

#[test]
fn a_merge_that_beat_the_cancel_is_recorded_as_merged_and_reported() -> Result<()> {
    let rig = reviewed_rig()?;
    cancel_at(&rig, "merge_pr")?;
    run_reviewed(&rig)?;

    assert_eq!(effects(&rig)?, (1, 1, 1));
    assert_ended_cancelled(&rig)?;
    assert!(rig.kinds()?.contains(&"pr-merged"));
    let (_, notes) = told(&rig)?;
    assert!(
        notes.iter().any(|n| n.contains("already merged")),
        "{notes:?}"
    );
    Ok(())
}

/// The daemon died while shipping: the next one only has the ledger.
#[test]
fn a_job_cancelled_after_its_daemon_died_mid_ship_is_released_and_reported() -> Result<()> {
    let rig = Rig::new(vec![])?;
    plan_of(&rig, &["implement", "ship"])?;
    let claimed = claim(&rig, "dead", "a")?.ok_or_else(|| anyhow!("nothing to claim"))?;
    let pushed = EventPayload::SandboxAudit {
        profile_hash: "daemon-ship".to_owned(),
        mounts: vec![],
        egress_allowlist: vec![],
        blocked_requests: vec![],
        mcp_activations: vec![],
        diff_policy_result: None,
        pushed_ref: Some("origin/pizza/J1".to_owned()),
        pr_url: None,
    };
    for (id, payload) in [("done", EventPayload::StageSucceeded {}), ("push", pushed)] {
        let event = NewEvent {
            id: id.to_owned(),
            job_id: JobId::new("J1"),
            stage_id: Some(claimed.stage_id.clone()),
            ts_ms: 0,
            actor: Actor::Daemon,
            payload,
        };
        rig.with_store(|s| s.append_event(event))?;
    }
    cancel_on(rig._dir.path().join("l.db"))();

    rig.env.now.fetch_add(3_600_000, Ordering::SeqCst);
    rig.worker().reap()?;
    rig.worker().tick()?;

    assert_eq!(effects(&rig)?, (0, 0, 0));
    assert_ended_cancelled(&rig)?;
    let (_, notes) = told(&rig)?;
    assert_eq!(notes.len(), 1, "{notes:?}");
    Ok(())
}

/// An agent whose process appears only after the cancel, and ignores the
/// polite signal.
struct Late {
    ledger: PathBuf,
    ended: Arc<Mutex<Option<i32>>>,
}

impl Agent for Late {
    fn run(&self, _: &Invocation, on_spawn: &mut dyn FnMut(u32)) -> Result<AgentOutput> {
        cancel_on(self.ledger.clone())();
        let mut child = Command::new("sh")
            .args(["-c", "trap '' TERM; exec sleep 5"])
            .process_group(0)
            .spawn()?;
        std::thread::sleep(Duration::from_millis(100));
        on_spawn(child.id());
        *acquire(&self.ended, "ended")? = child.wait()?.signal();
        Err(anyhow!("agent stopped"))
    }
}

#[test]
fn an_agent_spawned_after_the_cancel_is_stopped_at_once() -> Result<()> {
    let mut rig = Rig::new(vec![])?;
    let ended = Arc::new(Mutex::new(None));
    rig.fleet = Fleet::new(vec![(
        "claude".to_owned(),
        AdapterKind::Claude,
        Box::new(Late {
            ledger: rig._dir.path().join("l.db"),
            ended: Arc::clone(&ended),
        }) as Box<dyn Agent>,
    )]);

    rig.worker().tick()?;

    assert_eq!(*acquire(&ended, "ended")?, Some(9));
    assert_ended_cancelled(&rig)
}
