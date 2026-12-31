//! The whole factory, from submit to a merged pull request.
//!
//! The ledger sequences are exact on purpose: a change that adds, drops or
//! reorders an event of a job updates the list here.

mod harness;

use harness::factory::Scenario;
use harness::TestResult;
use serde_json::json;

/// Triage, then the start of the job's plan.
const INTAKE: &[&str] = &[
    "job-submitted",
    "context-read",
    "artifact-recorded",
    "budget-estimated",
    "triage-completed",
];

/// A stage up to the point where its agent has finished.
const AGENT_RUN: &[&str] = &[
    "stage-planned",
    "stage-claimed",
    "stage-started",
    "agent-invoked",
    "sandbox-audit",
    "artifact-recorded",
    "agent-finished",
    "stage-budget-recorded",
];

/// A stage that leaves only its handoff.
const PLAIN_STAGE: &[&str] = &["artifact-recorded", "handoff-written", "stage-succeeded"];

/// The job's events up to the decision about its pull request.
fn until_the_merge_decision() -> Vec<&'static str> {
    let disambiguate = PLAIN_STAGE;
    // The spec stage also records its two spec files.
    let spec: &[&str] = &[
        "artifact-recorded",
        "artifact-recorded",
        "artifact-recorded",
        "handoff-written",
        "stage-succeeded",
    ];
    let implement = PLAIN_STAGE;
    // The review stage also records its verdict and its report, and the first
    // copy of each.
    let review: &[&str] = &[
        "artifact-recorded",
        "artifact-recorded",
        "artifact-recorded",
        "artifact-recorded",
        "artifact-recorded",
        "handoff-written",
        "stage-succeeded",
    ];
    // Shipping: the PR body, then what was pushed and opened.
    let ship: &[&str] = &["artifact-recorded", "sandbox-audit"];
    [
        INTAKE,
        AGENT_RUN,
        disambiguate,
        AGENT_RUN,
        spec,
        AGENT_RUN,
        implement,
        AGENT_RUN,
        review,
        ship,
    ]
    .concat()
}

#[test]
fn a_submitted_job_ends_as_a_merged_pull_request() -> TestResult {
    let run = Scenario::default().run()?;

    assert_eq!(run.state, "completed");
    let mut expected = until_the_merge_decision();
    expected.extend(["pr-merged", "job-completed"]);
    assert_eq!(run.kinds(), expected);
    assert_eq!(
        run.stages(),
        ["disambiguate", "spec", "implement", "review"]
    );
    assert_eq!(
        run.event("pr-merged")?.payload["pr_url"],
        "https://github.com/o/r/pull/1"
    );
    assert_eq!(
        run.gh_calls()?,
        ["pr create", "pr view", "pr ready", "pr merge"]
    );
    assert_eq!(run.remote_git(&["show", "main:greeting.txt"])?, "hello");
    Ok(())
}

#[test]
fn with_auto_merge_off_the_pull_request_stays_open() -> TestResult {
    let run = Scenario {
        env: &[("PIZZA_DELIVERY_AUTO_MERGE", "0")],
        ..Scenario::default()
    }
    .run()?;

    let mut expected = until_the_merge_decision();
    expected.extend(["pr-not-merged", "job-completed"]);
    assert_eq!(run.kinds(), expected);
    assert_eq!(run.gh_calls()?, ["pr create", "pr view"]);
    assert!(run.remote_git(&["show", "main:greeting.txt"]).is_err());
    Ok(())
}

#[test]
fn a_failing_agent_ends_the_job_without_a_pull_request() -> TestResult {
    let run = Scenario {
        implement: "exit 1",
        ..Scenario::default()
    }
    .run()?;

    assert_eq!(run.state, "failed");
    assert!(run.gh_calls()?.is_empty());
    Ok(())
}

#[test]
fn with_failing_ci_the_pull_request_is_never_merged() -> TestResult {
    let run = Scenario {
        ci: "FAILURE",
        ..Scenario::default()
    }
    .run()?;

    // One automatic fix round, then the job is handed to a person.
    assert_eq!(run.state, "needs-human");
    assert!(run.stages().contains(&"fix"));
    assert!(!run.gh_calls()?.contains(&"pr merge".to_owned()));
    assert!(run.remote_git(&["show", "main:greeting.txt"]).is_err());
    Ok(())
}

#[test]
fn shipping_reports_both_sides_of_a_rename() -> TestResult {
    let run = Scenario {
        prompt: "rename the workflow",
        base_files: &[(".github/workflows/café.yml", "name: ci")],
        implement: "git mv '.github/workflows/café.yml' '.github/workflows/ci.yml' && \
                    git commit -qm 'Rename workflow'",
        ..Scenario::default()
    }
    .run()?;

    let audit = run
        .events
        .iter()
        .find(|row| row.kind == "sandbox-audit" && row.payload["pr_url"].is_string())
        .ok_or("missing shipping audit")?;
    assert_eq!(
        audit.payload["diff_policy_result"],
        json!("sensitive: .github/workflows/café.yml, .github/workflows/ci.yml")
    );
    Ok(())
}

#[test]
fn shipping_lists_build_package_and_agent_instruction_files() -> TestResult {
    let run = Scenario {
        prompt: "update CI, build, package and agent instructions",
        base_files: &[
            (".github/workflows/ci.yml", "name: ci"),
            ("AGENTS.md", "Repository instructions"),
            ("build.rs", "fn main() {}"),
            ("web/package.json", "{}"),
            ("README.md", "Readme"),
        ],
        implement: "echo '# Updated' >> .github/workflows/ci.yml && \
                    echo 'More instructions' >> AGENTS.md && \
                    echo '// Updated' >> build.rs && \
                    echo '{\"scripts\":{\"test\":\"true\"}}' > web/package.json && \
                    echo 'ordinary change' >> README.md && \
                    git commit -qam 'Update development files'",
        ..Scenario::default()
    }
    .run()?;

    let audit = run
        .events
        .iter()
        .find(|row| row.kind == "sandbox-audit" && row.payload["pr_url"].is_string())
        .ok_or("missing shipping audit")?;
    assert_eq!(
        audit.payload["diff_policy_result"],
        json!("sensitive: .github/workflows/ci.yml, AGENTS.md, build.rs, web/package.json")
    );
    Ok(())
}

#[test]
fn an_unprotected_workflow_change_can_merge() -> TestResult {
    let run = Scenario {
        prompt: "add the CI workflow and update the documentation",
        protected_paths: &["docs/private"],
        implement: "mkdir -p .github/workflows docs/private-notes && \
                    echo 'name: ci' > .github/workflows/ci.yml && \
                    echo 'notes' > docs/private-notes/readme.md && \
                    git add .github/workflows/ci.yml docs/private-notes/readme.md && \
                    git commit -qm 'Add workflow and notes'",
        ..Scenario::default()
    }
    .run()?;

    assert_eq!(run.state, "completed");
    assert!(run.gh_calls()?.contains(&"pr merge".to_owned()));
    assert_eq!(
        run.remote_git(&["show", "main:.github/workflows/ci.yml"])?,
        "name: ci"
    );
    assert_eq!(
        run.event("pr-merged")?.payload["sensitive_paths"],
        json!([".github/workflows/ci.yml"])
    );
    Ok(())
}

#[test]
fn a_change_under_an_owner_protected_path_is_left_open() -> TestResult {
    let run = Scenario {
        prompt: "update the policy file",
        base_files: &[("policy/merge.txt", "Protected policy")],
        protected_paths: &["./policy/"],
        implement: "echo 'new rule' >> policy/merge.txt && git commit -qam 'Update policy'",
        ..Scenario::default()
    }
    .run()?;

    assert_eq!(run.state, "completed");
    assert!(!run.gh_calls()?.contains(&"pr ready".to_owned()));
    assert!(!run.gh_calls()?.contains(&"pr merge".to_owned()));
    assert!(run.event("pr-not-merged")?.payload["reason"]
        .as_str()
        .is_some_and(|reason| reason.contains("policy/merge.txt")));
    assert_eq!(
        run.remote_git(&["show", "main:policy/merge.txt"])?,
        "Protected policy"
    );
    assert_eq!(
        run.event("pr-not-merged")?.payload["sensitive_paths"],
        json!(["policy/merge.txt"])
    );
    Ok(())
}
