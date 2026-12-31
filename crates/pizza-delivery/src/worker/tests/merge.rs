use super::*;

const PR_URL: &str = "https://github.com/o/r/pull/7";

fn merge_events(rig: &Rig) -> Result<Vec<EventPayload>> {
    Ok(rig
        .timeline()?
        .into_iter()
        .map(|e| e.payload)
        .filter(|p| {
            matches!(
                p,
                EventPayload::PrMerged { .. } | EventPayload::PrNotMerged { .. }
            )
        })
        .collect())
}

fn not_merged_reason(rig: &Rig) -> Result<String> {
    match merge_events(rig)?.pop() {
        Some(EventPayload::PrNotMerged { reason, .. }) => Ok(reason),
        other => Err(anyhow!("expected a not-merged event, got {other:?}")),
    }
}

fn run_reviewed(rig: &Rig) -> Result<()> {
    plan_of(rig, &["implement", "review", "ship"])?;
    for _ in 0..3 {
        rig.worker().tick()?;
    }
    Ok(())
}

fn reviewed_rig() -> Result<Rig> {
    Rig::new(vec![good(), good_review()])
}

#[test]
fn a_reviewed_clean_job_has_its_pr_merged_and_the_ledger_says_so() -> Result<()> {
    let rig = reviewed_rig()?;
    *acquire(&rig.git.files, "files")? = vec!["src/a.rs".to_owned()];

    run_reviewed(&rig)?;

    assert_eq!(rig.job_state()?, JobState::Completed);
    assert_eq!(
        *acquire(&rig.git.merges, "merges")?,
        vec![PR_URL.to_owned()]
    );
    assert_eq!(
        merge_events(&rig)?,
        vec![EventPayload::PrMerged {
            pr_url: PR_URL.to_owned(),
            sensitive_paths: vec![],
        }]
    );
    Ok(())
}

#[test]
fn infrastructure_changes_with_approved_review_can_merge() -> Result<()> {
    let rig = reviewed_rig()?;
    *acquire(&rig.git.files, "files")? = vec![".github/workflows/ci.yml".to_owned()];

    run_reviewed(&rig)?;

    assert_eq!(
        *acquire(&rig.git.merges, "merges")?,
        vec![PR_URL.to_owned()]
    );
    assert_eq!(acquire(&rig.git.ready_checks, "ready_checks")?.len(), 1);
    assert_eq!(rig.job_state()?, JobState::Completed);
    Ok(())
}

#[test]
fn a_pr_that_is_not_ready_is_left_open_with_the_reason_recorded() -> Result<()> {
    let rig = reviewed_rig()?;
    *acquire(&rig.git.blocked, "blocked")? = Some("checks failing: ci".to_owned());

    run_reviewed(&rig)?;

    assert!(acquire(&rig.git.merges, "merges")?.is_empty());
    assert_eq!(not_merged_reason(&rig)?, "checks failing: ci");
    assert_eq!(rig.job_state()?, JobState::NeedsHuman);
    Ok(())
}

#[test]
fn a_failing_readiness_check_never_fails_the_job() -> Result<()> {
    let rig = reviewed_rig()?;
    rig.git.readiness_fails.store(true, Ordering::SeqCst);

    run_reviewed(&rig)?;

    assert!(not_merged_reason(&rig)?.contains("gh unavailable"));
    assert_eq!(rig.job_state()?, JobState::Completed);
    Ok(())
}

#[test]
fn a_rejected_merge_never_fails_the_job() -> Result<()> {
    let rig = reviewed_rig()?;
    rig.git.merge_fails.store(true, Ordering::SeqCst);

    run_reviewed(&rig)?;

    assert!(not_merged_reason(&rig)?.contains("merge rejected"));
    assert_eq!(rig.job_state()?, JobState::Completed);
    Ok(())
}

#[test]
fn the_auto_merge_switch_turns_merging_off() -> Result<()> {
    let mut rig = reviewed_rig()?;
    rig.config.auto_merge = false;

    run_reviewed(&rig)?;

    assert_eq!(acquire(&rig.git.ready_checks, "ready_checks")?.len(), 1);
    assert!(acquire(&rig.git.merges, "merges")?.is_empty());
    assert!(not_merged_reason(&rig)?.contains("auto-merge is disabled"));
    assert_eq!(acquire(&rig.git.prs, "prs")?.len(), 1);
    Ok(())
}

#[test]
fn a_job_without_a_review_stage_is_not_merged() -> Result<()> {
    let rig = Rig::new(vec![good()])?;
    plan_of(&rig, &["implement", "ship"])?;

    rig.worker().tick()?;
    rig.worker().tick()?;

    assert!(acquire(&rig.git.merges, "merges")?.is_empty());
    assert!(not_merged_reason(&rig)?.contains("review"));
    Ok(())
}

#[test]
fn a_review_that_still_has_blocking_findings_does_not_merge() -> Result<()> {
    let scripts = std::iter::once(good())
        .chain((0..8).flat_map(|_| [blocking_review(), good()]))
        .collect();
    let rig = Rig::new(scripts)?;
    plan_of(&rig, &["implement", "review", "ship"])?;

    for _ in 0..30 {
        rig.worker().tick()?;
    }

    assert!(acquire(&rig.git.merges, "merges")?.is_empty());
    assert!(not_merged_reason(&rig)?.contains("blocking"));
    Ok(())
}

fn reviewing(verdict: &'static str) -> Script {
    Script {
        review: Some(verdict),
        ..good_review()
    }
}

/// Runs implement, review and ship with `scripts` as the successive runs after
/// the implementation.
fn run_with_scripts(scripts: Vec<Script>) -> Result<Rig> {
    let rig = Rig::new(std::iter::once(good()).chain(scripts).collect())?;
    plan_of(&rig, &["implement", "review", "ship"])?;
    tick_until_stopped(&rig);
    Ok(rig)
}

fn tick_until_stopped(rig: &Rig) {
    for _ in 0..8 {
        // Scripts run out on purpose once the job should have stopped.
        let _ = rig.worker().tick();
    }
}

fn run_with_reports(verdicts: &[&'static str]) -> Result<Rig> {
    run_with_scripts(verdicts.iter().map(|v| reviewing(v)).collect())
}

fn prompts(rig: &Rig) -> Result<Vec<String>> {
    Ok(acquire(&rig.prompts, "prompts")?.clone())
}

fn merged(rig: &Rig) -> Result<bool> {
    Ok(!acquire(&rig.git.merges, "merges")?.is_empty())
}

fn job_failed(rig: &Rig) -> Result<bool> {
    Ok(rig
        .timeline()?
        .iter()
        .any(|e| matches!(e.payload, EventPayload::JobFailed { .. })))
}

fn planned_a_fix(rig: &Rig) -> Result<bool> {
    Ok(rig.kinds()?.contains(&"plan-amended"))
}

fn first_report(rig: &Rig) -> Result<String> {
    let path = rig
        .config
        .data_dir
        .join("jobs/J1/stages/2-review/review-first.json");
    Ok(std::fs::read_to_string(path)?)
}

/// Approves, with a field the format does not have.
const EXTRA_FIELD: &str = r#"{"decision":"approve","would_merge":true,"does_what_was_asked":{"answer":"yes","why":"it does"},"code_quality":{"answer":"good","why":"tidy"},"findings":[],"criteria":[],"note":"ok"}"#;
/// Holds the change back, in the wrong format.
const HELD_BACK: &str =
    r#"{"decision":"reject","findings":["1. [blocking] the login page is broken"]}"#;
const CUT_OFF: &str = r#"{"decision":"approve","findings":[{"blocking":"#;
const REPAIR_MARKER: &str = "Rewrite it in that format";

#[test]
fn a_badly_formatted_review_is_repaired_and_the_first_report_is_kept() -> Result<()> {
    let rig = run_with_reports(&[EXTRA_FIELD, APPROVED])?;

    let prompts = prompts(&rig)?;
    assert!(prompts[2].contains(REPAIR_MARKER));
    assert!(prompts[2].contains(EXTRA_FIELD));
    assert_eq!(first_report(&rig)?, EXTRA_FIELD);
    assert!(merged(&rig)?);
    Ok(())
}

#[test]
fn a_failed_repair_gets_one_new_review_and_then_the_stage_fails() -> Result<()> {
    let rig = run_with_reports(&[EXTRA_FIELD, "{}", "", APPROVED])?;

    let prompts = prompts(&rig)?;
    assert_eq!(prompts.len(), 4);
    assert!(prompts[2].contains(REPAIR_MARKER));
    assert!(!prompts[3].contains(REPAIR_MARKER));
    assert!(prompts[3].contains(EXTRA_FIELD));
    assert_eq!(first_report(&rig)?, EXTRA_FIELD);
    assert!(!merged(&rig)? && job_failed(&rig)?);
    Ok(())
}

#[test]
fn an_empty_or_cut_off_report_is_reviewed_again_and_never_repaired() -> Result<()> {
    for original in ["", CUT_OFF] {
        let rig = run_with_reports(&[original, "", APPROVED])?;

        let prompts = prompts(&rig)?;
        assert_eq!(prompts.len(), 3, "{original:?}");
        assert!(!prompts[2].contains(REPAIR_MARKER), "{original:?}");
        assert!(!merged(&rig)? && job_failed(&rig)?, "{original:?}");
    }
    Ok(())
}

#[test]
fn a_repair_cannot_approve_what_the_first_report_held_back() -> Result<()> {
    let markdown = Script {
        report: Some("**Decision:** reject"),
        ..reviewing(EXTRA_FIELD)
    };
    for first in [reviewing(HELD_BACK), markdown] {
        let rig = run_with_scripts(vec![first, reviewing(APPROVED), reviewing("")])?;

        assert!(prompts(&rig)?[2].contains(REPAIR_MARKER));
        assert!(!merged(&rig)? && job_failed(&rig)?);
    }
    Ok(())
}

#[test]
fn a_retry_that_writes_no_verdict_never_reads_the_earlier_one() -> Result<()> {
    let no_handoff = Script {
        handoff: None,
        ..reviewing(APPROVED)
    };
    let nothing = || Script {
        review: None,
        ..good_review()
    };
    let rig = run_with_scripts(vec![no_handoff, nothing(), nothing()])?;

    assert_eq!(prompts(&rig)?.len(), 4);
    assert!(!merged(&rig)? && job_failed(&rig)?);
    Ok(())
}

#[test]
fn a_rejection_from_a_failed_attempt_outlives_a_later_approval() -> Result<()> {
    let no_handoff = Script {
        handoff: None,
        ..reviewing(REJECTED)
    };
    let timed_out = Script {
        timed_out: true,
        ..reviewing(REJECTED)
    };
    for first in [no_handoff, timed_out] {
        let rig = run_with_scripts(vec![first, reviewing(APPROVED)])?;

        assert_eq!(first_report(&rig)?, REJECTED);
        assert!(planned_a_fix(&rig)? && !merged(&rig)?);
    }
    Ok(())
}

#[test]
fn an_unreadable_report_is_kept_and_repaired_even_without_a_handoff() -> Result<()> {
    let no_handoff = Script {
        handoff: None,
        ..reviewing(HELD_BACK)
    };
    let rig = run_with_scripts(vec![no_handoff, reviewing(APPROVED), reviewing("")])?;

    assert!(prompts(&rig)?[2].contains(REPAIR_MARKER));
    assert_eq!(first_report(&rig)?, HELD_BACK);
    assert!(!merged(&rig)?);
    Ok(())
}

#[test]
fn prose_about_merging_does_not_block_an_approval() -> Result<()> {
    const PROSE: &str = r#"{"decision":"approve","would_merge":true,"does_what_was_asked":{"answer":"yes","why":"it must not be merged into a release, and is not"},"code_quality":{"answer":"good","why":"tidy"},"findings":[],"criteria":[{"text":"two records cannot be merged","result":"met","proof":"test"}]}"#;
    let rig = run_with_reports(&[PROSE])?;

    assert!(merged(&rig)?);
    Ok(())
}

#[test]
fn the_fix_stage_is_told_why_the_review_rejected_the_change() -> Result<()> {
    const UNWILLING: &str = r#"{"decision":"approve","would_merge":false,"does_what_was_asked":{"answer":"yes","why":"it does"},"code_quality":{"answer":"good","why":"the migration drops a column"},"findings":[],"criteria":[]}"#;
    let rig = run_with_scripts(vec![reviewing(UNWILLING), good()])?;

    let fix = prompts(&rig)?[2].clone();
    assert!(fix.contains("would not merge this change"), "{fix}");
    assert!(fix.contains("the migration drops a column"), "{fix}");
    assert!(!merged(&rig)?);
    Ok(())
}

#[test]
fn an_unverified_criterion_is_passed_on_without_blocking_the_merge() -> Result<()> {
    const UNVERIFIED: &str = r#"{"decision":"approve","would_merge":true,"does_what_was_asked":{"answer":"yes","why":"it does"},"code_quality":{"answer":"good","why":"tidy"},"findings":[],"criteria":[{"text":"works on macOS","result":"not_verified","proof":"no mac here"}]}"#;
    let rig = run_with_reports(&[UNVERIFIED])?;

    assert!(merged(&rig)?);
    assert!(rig
        .timeline()?
        .iter()
        .any(|e| { format!("{:?}", e.payload).contains("could not verify: works on macOS") }));
    Ok(())
}

#[test]
fn the_repair_flow_carries_on_after_a_daemon_restart() -> Result<()> {
    let rig = Rig::new(vec![
        good(),
        reviewing(HELD_BACK),
        reviewing(APPROVED),
        reviewing(""),
    ])?;
    plan_of(&rig, &["implement", "review", "ship"])?;
    let restart = || -> Result<()> {
        let reopened = SqliteStore::open(&rig.config.data_dir.join("l.db"))?;
        *acquire(&rig.store, "store")? = Box::new(reopened);
        Ok(())
    };
    for _ in 0..6 {
        restart()?;
        let _ = rig.worker().tick();
    }

    let prompts = prompts(&rig)?;
    assert!(prompts[2].contains(REPAIR_MARKER));
    assert!(prompts[2].contains("the login page is broken"));
    assert!(!prompts[3].contains(REPAIR_MARKER));
    assert!(!merged(&rig)? && job_failed(&rig)?);
    Ok(())
}

#[test]
fn a_review_saved_before_verdicts_still_decides_the_merge() -> Result<()> {
    let rig = reviewed_rig()?;
    run_reviewed(&rig)?;
    for (saved, passes) in [
        ("## Findings\n- [blocking] broken\n", false),
        ("## Findings\n- [non-blocking] nit\n", true),
    ] {
        std::fs::write(rig.config.data_dir.join("saved.md"), saved)?;
        rig.worker().record_file(
            &JobId::new("J1"),
            None,
            "review-report",
            Path::new("saved.md"),
        )?;

        let outcome = rig.worker().review_passed(&rig.timeline()?);
        assert_eq!(outcome.is_ok(), passes, "{saved:?}: {outcome:?}");
    }
    Ok(())
}

fn parent_audit(pr_url: Option<&str>) -> EventPayload {
    EventPayload::SandboxAudit {
        profile_hash: "daemon-ship".into(),
        mounts: vec![],
        egress_allowlist: vec![],
        blocked_requests: vec![],
        mcp_activations: vec![],
        diff_policy_result: Some("clean".into()),
        pushed_ref: Some("origin/pizza/J0".into()),
        pr_url: pr_url.map(str::to_owned),
    }
}

fn follow_up_rig(parent_events: Vec<EventPayload>) -> Result<Rig> {
    let rig = Rig::build(
        vec![("claude", AdapterKind::Claude, vec![good(), good_review()])],
        "",
        Some(FollowUp {
            parent: JobId::new("J0"),
            entries: vec![],
            reply: "r".into(),
        }),
    )?;
    {
        let mut store = acquire(&rig.store, "store")?;
        store.enqueue_job(NewJob {
            id: JobId::new("J0"),
            event_id: "E00".into(),
            prompt: "parent".into(),
            repo: Some("/src/my repo".into()),
            priority: Priority::Normal,
            follow_up: None,
            options: None,
            submitted_at_ms: 0,
        })?;
    }
    for payload in parent_events {
        rig.worker().append(&JobId::new("J0"), None, payload)?;
    }
    rig.worker()
        .append(&JobId::new("J0"), None, EventPayload::JobCompleted {})?;
    Ok(rig)
}

#[test]
fn a_follow_up_waits_for_its_parents_pr_to_merge_first() -> Result<()> {
    let rig = follow_up_rig(vec![parent_audit(Some("https://github.com/o/r/pull/3"))])?;

    run_reviewed(&rig)?;

    assert!(acquire(&rig.git.merges, "merges")?.is_empty());
    assert!(not_merged_reason(&rig)?.contains("J0"));
    Ok(())
}

#[test]
fn a_follow_up_merges_once_its_parents_pr_is_merged() -> Result<()> {
    let rig = follow_up_rig(vec![
        parent_audit(Some("https://github.com/o/r/pull/3")),
        EventPayload::PrMerged {
            pr_url: "https://github.com/o/r/pull/3".into(),
            sensitive_paths: vec![],
        },
    ])?;

    run_reviewed(&rig)?;

    assert_eq!(
        *acquire(&rig.git.merges, "merges")?,
        vec![PR_URL.to_owned()]
    );
    Ok(())
}

const LOCAL_IMPLEMENT: &str = r#"
[[rules]]
stage = "implement"
chain = [{ agent = "claude", model = "ollama/qwen-test" }]
"#;

#[test]
fn local_model_work_in_a_repo_without_ci_is_left_open() -> Result<()> {
    let rig = Rig::with_chain(
        vec![("claude", AdapterKind::Claude, vec![good(), good_review()])],
        LOCAL_IMPLEMENT,
    )?;
    rig.git.no_checks.store(true, Ordering::SeqCst);

    run_reviewed(&rig)?;

    assert_eq!(rig.job_state()?, JobState::Completed);
    assert!(acquire(&rig.git.merges, "merges")?.is_empty());
    assert!(not_merged_reason(&rig)?.contains("no CI checks"));
    Ok(())
}

#[test]
fn cloud_model_work_in_a_repo_without_ci_still_merges() -> Result<()> {
    let rig = reviewed_rig()?;
    rig.git.no_checks.store(true, Ordering::SeqCst);

    run_reviewed(&rig)?;

    assert_eq!(
        *acquire(&rig.git.merges, "merges")?,
        vec![PR_URL.to_owned()]
    );
    Ok(())
}

#[test]
fn a_red_ci_leaves_the_job_needing_a_human_not_completed() -> Result<()> {
    let rig = reviewed_rig()?;
    *acquire(&rig.git.blocked, "blocked")? = Some("checks failing: Build (bun)".to_owned());

    run_reviewed(&rig)?;

    assert_eq!(rig.job_state()?, JobState::NeedsHuman);
    assert!(acquire(&rig.git.merges, "merges")?.is_empty());
    assert!(not_merged_reason(&rig)?.contains("checks failing"));
    Ok(())
}

fn red_ci(base_also_failing: bool) -> crate::git::CiFailure {
    crate::git::CiFailure {
        checks: vec!["Build (bun)".to_owned()],
        base_also_failing,
        log: "error: boom".to_owned(),
    }
}

fn fix_stages(rig: &Rig) -> Result<usize> {
    Ok(fold_stages(&rig.timeline()?)
        .iter()
        .filter(|s| s.name == "fix")
        .count())
}

#[test]
fn a_red_ci_gets_one_fix_round_with_the_failure_then_needs_a_human() -> Result<()> {
    let rig = Rig::new(vec![good(), good_review(), good(), good_review()])?;
    *acquire(&rig.git.blocked, "blocked")? = Some("checks failing: Build (bun)".to_owned());
    *acquire(&rig.git.ci, "ci")? = Some(red_ci(false));
    plan_of(&rig, &["implement", "review", "ship"])?;

    for _ in 0..6 {
        rig.worker().tick()?;
    }

    assert_eq!(fix_stages(&rig)?, 1);
    let reviews = fold_stages(&rig.timeline()?)
        .iter()
        .filter(|s| s.name == "review")
        .count();
    assert_eq!(reviews, 2);
    assert!(rig
        .prompts()?
        .iter()
        .any(|p| p.contains("Build (bun)") && p.contains("error: boom")));
    assert_eq!(rig.job_state()?, JobState::NeedsHuman);
    Ok(())
}

#[test]
fn a_red_ci_that_also_fails_on_the_base_branch_gets_no_fix_round() -> Result<()> {
    let rig = reviewed_rig()?;
    *acquire(&rig.git.blocked, "blocked")? = Some("checks failing: Build (bun)".to_owned());
    *acquire(&rig.git.ci, "ci")? = Some(red_ci(true));

    run_reviewed(&rig)?;

    assert_eq!(fix_stages(&rig)?, 0);
    assert_eq!(rig.job_state()?, JobState::NeedsHuman);
    Ok(())
}

#[test]
fn checks_are_awaited_even_when_the_pr_is_not_eligible_to_merge() -> Result<()> {
    let mut rig = reviewed_rig()?;
    rig.config.trust.repos.insert(
        "/src/my repo".to_owned(),
        pizza_delivery_core::sandbox::RepoTrust {
            protected_paths: vec!["flake.nix".to_owned()],
            ..Default::default()
        },
    );
    *acquire(&rig.git.files, "files")? = vec!["flake.nix".to_owned()];

    run_reviewed(&rig)?;

    assert_eq!(acquire(&rig.git.ready_checks, "ready_checks")?.len(), 1);
    assert!(acquire(&rig.git.merges, "merges")?.is_empty());
    Ok(())
}

#[test]
fn a_job_linking_an_open_pr_works_on_and_pushes_to_that_prs_branch() -> Result<()> {
    let rig = reviewed_rig()?;
    *acquire(&rig.git.pr_head, "pr_head")? = Some("feature/x".to_owned());
    *acquire(&rig.git.files, "files")? = vec!["src/a.rs".to_owned()];

    run_reviewed(&rig)?;

    let worktrees = acquire(&rig.git.pr_worktrees, "pr_worktrees")?.clone();
    assert!(!worktrees.is_empty() && worktrees.iter().all(|b| b == "feature/x"));
    let pushes = acquire(&rig.git.pushes, "pushes")?.clone();
    assert_eq!(
        pushes,
        [("origin".to_owned(), "pizza/J1:feature/x".to_owned())]
    );
    Ok(())
}

#[test]
fn a_job_without_a_linked_open_pr_gets_its_own_branch() -> Result<()> {
    let rig = reviewed_rig()?;
    *acquire(&rig.git.files, "files")? = vec!["src/a.rs".to_owned()];

    run_reviewed(&rig)?;

    assert!(acquire(&rig.git.pr_worktrees, "pr_worktrees")?.is_empty());
    let pushes = acquire(&rig.git.pushes, "pushes")?.clone();
    assert_eq!(pushes, [("origin".to_owned(), "pizza/J1".to_owned())]);
    Ok(())
}
