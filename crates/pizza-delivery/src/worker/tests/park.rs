use super::*;

// Park scenario model (worker/stage.rs verdict + core next_claim/fold_stages).
//
// | scenario                                   | expected                                          |
// |--------------------------------------------|---------------------------------------------------|
// | reset before now + MIN_PARK_MS             | park until now + MIN_PARK_MS (floor)              |
// | reset at/before now (core next_claim)      | claimable (see core stage tests)                  |
// | park twice                                 | latest park wins, attempt never underflows        |
// | another agent still available              | no park, falls back and completes                 |
// | one skipped + one quota-exhausted          | park until the earliest wait of either            |
// | park then cancel                           | never claimed again                               |
// | provider error only (no waits)             | job FAILS, no job-parked                          |
// | quota of agent A / job J1                  | does not block job J2 on agent B                  |
// | park/unpark cycles                         | stage attempt unchanged (no retry consumed)       |
// | exhausted, reset_known=false               | park until now + default_backoff_ms               |

const RESET_AT_10S: &str = "{\"type\":\"rate_limit_event\",\"rate_limit_info\":{\"status\":\"rejected\",\"resetsAt\":10}}\n{\"type\":\"result\",\"is_error\":true,\"terminal_reason\":\"api_error\",\"api_error_status\":429}\n";

fn exhausted(stdout: &'static str) -> Script {
    Script {
        handoff: None,
        stdout,
        exit_code: 1,
        ..Script::default()
    }
}

fn parks(rig: &Rig) -> Result<Vec<i64>> {
    Ok(rig
        .timeline()?
        .into_iter()
        .filter_map(|e| match e.payload {
            EventPayload::JobParked { until_ms, .. } => Some(until_ms),
            _ => None,
        })
        .collect())
}

fn invoked(rig: &Rig) -> Result<Vec<String>> {
    Ok(rig
        .timeline()?
        .into_iter()
        .filter_map(|e| match e.payload {
            EventPayload::AgentInvoked { agent, .. } => Some(agent),
            _ => None,
        })
        .collect())
}

#[test]
fn a_reset_sooner_than_the_minimum_park_is_floored_to_now_plus_min_park() -> Result<()> {
    let rig = Rig::new(vec![exhausted(RESET_AT_10S), good()])?;
    rig.env.now.store(9_500, Ordering::SeqCst);

    rig.worker().tick()?;

    assert_eq!(parks(&rig)?, [9_500 + MIN_PARK_MS]);
    assert_eq!(rig.job_state()?, JobState::WaitingForQuota);
    Ok(())
}

#[test]
fn a_parked_job_is_claimable_exactly_at_the_floored_park_time() -> Result<()> {
    let rig = Rig::new(vec![exhausted(RESET_AT_10S), good()])?;
    rig.env.now.store(9_500, Ordering::SeqCst);
    rig.worker().tick()?;

    rig.env.now.store(9_500 + MIN_PARK_MS - 1, Ordering::SeqCst);
    assert!(!rig.worker().tick()?);
    rig.env.now.store(9_500 + MIN_PARK_MS, Ordering::SeqCst);
    assert!(rig.worker().tick()?);
    assert_eq!(rig.job_state()?, JobState::Completed);
    Ok(())
}

#[test]
fn an_exhausted_agent_with_an_unknown_reset_parks_for_exactly_the_default_backoff() -> Result<()> {
    let rig = Rig::new(vec![exhausted(QUOTA_429)])?;

    rig.worker().tick()?;

    let backoff = rig.routing.default_backoff_ms;
    assert_eq!(parks(&rig)?, [100 + backoff]);
    Ok(())
}

#[test]
fn another_available_agent_prevents_a_park() -> Result<()> {
    let rig = Rig::with_chain(
        vec![
            ("claude", AdapterKind::Claude, vec![exhausted(RESET_AT_10S)]),
            ("claude-alt", AdapterKind::Claude, vec![good()]),
        ],
        CLAUDE_ALT_OWNER,
    )?;

    rig.worker().tick()?;

    assert!(parks(&rig)?.is_empty());
    assert_eq!(rig.job_state()?, JobState::Completed);
    Ok(())
}

#[test]
fn two_exhausted_agents_park_until_the_earlier_reset() -> Result<()> {
    let rig = Rig::with_chain(
        vec![
            ("claude", AdapterKind::Claude, vec![exhausted(RESET_AT_10S)]),
            (
                "claude-alt",
                AdapterKind::Claude,
                vec![exhausted(QUOTA_429)],
            ),
        ],
        CLAUDE_ALT_OWNER,
    )?;
    rig.worker().tick()?;
    assert_eq!(parks(&rig)?, [10_000]);
    Ok(())
}

#[test]
fn a_provider_error_with_no_quota_wait_fails_instead_of_parking() -> Result<()> {
    let rig = Rig::new(vec![exhausted(ERR_RESULT)])?;

    rig.worker().tick()?;

    assert_eq!(rig.job_state()?, JobState::Failed);
    assert!(parks(&rig)?.is_empty());
    Ok(())
}

#[test]
fn a_cancelled_parked_job_is_never_claimed_again() -> Result<()> {
    let rig = Rig::new(vec![exhausted(RESET_AT_10S), good()])?;
    rig.worker().tick()?;
    assert_eq!(rig.job_state()?, JobState::WaitingForQuota);
    rig.worker()
        .append(&JobId::new("J1"), None, EventPayload::JobCancelled {})?;

    rig.env.now.store(1_000_000_000, Ordering::SeqCst);

    assert!(!rig.worker().tick()?);
    assert_eq!(invoked(&rig)?, ["claude"]);
    Ok(())
}

#[test]
fn one_jobs_park_does_not_block_another_job_on_an_unaffected_agent() -> Result<()> {
    let rig = Rig::with_chain(
        vec![
            ("claude", AdapterKind::Claude, vec![exhausted(RESET_AT_10S)]),
            ("claude-alt", AdapterKind::Claude, vec![good(), good()]),
        ],
        CLAUDE_ALT_OWNER,
    )?;
    // Job one is parked far in the future; job two must still be claimed.
    rig.with_store(|s| {
        s.append_event(pizza_delivery_core::NewEvent {
            id: "P1".into(),
            job_id: JobId::new("J1"),
            stage_id: None,
            ts_ms: 100,
            actor: pizza_delivery_core::event::Actor::Daemon,
            payload: EventPayload::JobParked {
                until_ms: 9_999_999,
                reason: "quota".into(),
            },
        })
        .map(|_| ())
    })?;
    rig.with_store(|s| {
        s.enqueue_job(NewJob {
            id: JobId::new("J2"),
            event_id: "E2".into(),
            prompt: "second".into(),
            repo: Some("/src/my repo".into()),
            priority: Priority::Normal,
            follow_up: None,
            options: None,
            submitted_at_ms: 0,
        })
        .map(|_| ())
    })?;

    assert!(rig.worker().tick()?);

    let j2 = rig.with_store(|s| s.read_timeline(&JobId::new("J2")))?;
    assert!(j2
        .iter()
        .any(|e| matches!(e.payload, EventPayload::StageClaimed { .. })));
    Ok(())
}

#[test]
fn park_unpark_cycles_do_not_consume_retries() -> Result<()> {
    let rig = Rig::new(vec![
        exhausted(RESET_AT_10S),
        exhausted(RESET_AT_10S),
        exhausted(RESET_AT_10S),
        good(),
    ])?;
    let mut now = 100;
    for _ in 0..3 {
        rig.env.now.store(now, Ordering::SeqCst);
        assert!(rig.worker().tick()?);
        assert_eq!(rig.job_state()?, JobState::WaitingForQuota);
        now = parks(&rig)?.last().copied().unwrap_or_default().max(now) + 1;
    }
    rig.env.now.store(now.max(20_000), Ordering::SeqCst);
    rig.worker().tick()?;

    assert_eq!(rig.job_state()?, JobState::Completed);
    let attempts: Vec<u32> = fold_stages(&rig.timeline()?)
        .iter()
        .map(|s| s.attempt)
        .collect();
    assert_eq!(attempts, [1]);
    assert!(!rig.kinds()?.contains(&"stage-retried"));
    Ok(())
}
