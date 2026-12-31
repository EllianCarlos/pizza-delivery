import { expect, test } from "bun:test";
import type { EventView } from "./generated/EventView";
import type { JobView } from "./generated/JobView";
import type { JobDetailView } from "./generated/JobDetailView";
import type { StageView } from "./generated/StageView";
import {
  prLinkOf,
  visibleJobs,
  prStateText,
  artifactsOf,
  eventFamilies,
  eventFamily,
  filterEvents,
  formatCost,
  formatDuration,
  formatTokens,
  formatTotal,
  stageCost,
  stageTokens,
  groupByState,
  hashFor,
  jobSummary,
  pipelineLanes,
  problemsOf,
  routeFromHash,
  segmentsOf,
  stageRows,
  TOP_NAV_ROUTES,
  toolCallsOf,
  labelArtifact,
  topNavItems,
  visibleEvents,
} from "./model";

const ev = (cursor: number, kind: string, payload: unknown = {}): EventView => ({
  cursor,
  id: `E${cursor}`,
  job_id: "J1",
  stage_id: null,
  seq: cursor,
  ts_ms: cursor,
  actor: "daemon",
  kind,
  payload,
});

const job = (id: string, state: JobView["state"]): JobView => ({
  id,
  short_id: id.toLowerCase(),
  state,
  prompt: `prompt ${id}`,
  submitted_at_ms: 1,
});

test("the event family is the first word of the kind", () => {
  expect(eventFamily("stage-started")).toBe("stage");
  expect(eventFamily("quota-signal")).toBe("quota");
  expect(eventFamily("job-submitted")).toBe("job");
});

test("families are listed once, sorted, from the events present", () => {
  const events = [ev(1, "stage-started"), ev(2, "job-submitted"), ev(3, "stage-succeeded")];
  expect(eventFamilies(events)).toEqual(["job", "stage"]);
});

test("filtering by families keeps only matching events and none selected keeps all", () => {
  const events = [ev(1, "stage-started"), ev(2, "job-submitted"), ev(3, "quota-signal")];
  expect(filterEvents(events, new Set(["stage", "quota"])).map((e) => e.cursor)).toEqual([1, 3]);
  expect(filterEvents(events, new Set()).map((e) => e.cursor)).toEqual([1, 2, 3]);
});

test("artifacts are numbered by their position among the job's artifact events", () => {
  const events = [
    ev(1, "stage-started"),
    ev(2, "artifact-recorded", { kind: "spec", path: "jobs/J1/spec.md", sha256: "aa" }),
    ev(3, "artifact-recorded", { kind: "handoff", path: "jobs/J1/handoff.md", sha256: "bb" }),
  ];
  expect(artifactsOf(events)).toEqual([
    { index: 0, kind: "spec", path: "jobs/J1/spec.md", sha256: "aa" },
    { index: 1, kind: "handoff", path: "jobs/J1/handoff.md", sha256: "bb" },
  ]);
});

test("jobs are grouped into one column per state in a fixed order, empty columns kept", () => {
  const columns = groupByState([job("A", "running"), job("B", "queued"), job("C", "running")]);
  expect(columns.map((c) => c.state)).toEqual([
    "queued",
    "running",
    "waiting-for-quota",
    "needs-human",
    "completed",
    "failed",
    "cancelled",
  ]);
  expect(columns.find((c) => c.state === "running")?.jobs.map((j) => j.id)).toEqual(["A", "C"]);
  expect(columns.find((c) => c.state === "failed")?.jobs).toEqual([]);
});

test("a lane has one segment per planned stage in plan order, with run state when it exists", () => {
  const detail = {
    job: job("A", "running"),
    plan: {
      stages: [
        { name: "triage", reason: "r", tier: null, estimated_tokens: null, estimated_wall_ms: null },
        { name: "implement", reason: "r", tier: null, estimated_tokens: null, estimated_wall_ms: null },
        { name: "review", reason: "r", tier: null, estimated_tokens: null, estimated_wall_ms: null },
      ],
    },
    stages: [
      { id: "S1", n: 1, name: "triage", state: "succeeded", attempt: 1, usage: null },
      { id: "S2", n: 2, name: "implement", state: "running", attempt: 1, usage: null },
    ],
    feedback: [],
    spend: { tokens: { known: null, unknown_runs: 0, estimated_runs: 0 }, cost_microusd: { known: null, unknown_runs: 0, estimated_runs: 0 } },
  pull_requests: [],
    events: [],
  } satisfies JobDetailView;
  expect(segmentsOf(detail)).toEqual([
    { name: "triage", state: "succeeded" },
    { name: "implement", state: "running" },
    { name: "review", state: "pending" },
  ]);
  expect(pipelineLanes([detail])).toEqual([{ job: detail.job, segments: segmentsOf(detail) }]);
});

const usage = (over: Partial<NonNullable<StageView["usage"]>> = {}): NonNullable<StageView["usage"]> => ({
  model: "claude-sonnet-5-5",
  input_tokens: 1200,
  output_tokens: 300,
  cost_microusd: 25_000,
  wall_ms: 65_000,
  agent: "claude",
  candidate_position: 0,
  fresh_input_tokens: 200,
  cache_write_tokens: null,
  cache_read_tokens: 1000,
  reasoning_tokens: null,
  quality: "reported",
  ...over,
});

const stage = (id: string, name: string, state: StageView["state"], u: StageView["usage"]): StageView => ({
  id,
  n: 1,
  name,
  state,
  attempt: 1,
  usage: u,
});

const detailOf = (stages: StageView[], events: EventView[]): JobDetailView => ({
  spend: { tokens: { known: null, unknown_runs: 0, estimated_runs: 0 }, cost_microusd: { known: null, unknown_runs: 0, estimated_runs: 0 } },
  job: job("A", "running"),
  plan: { stages: [] },
  stages,
  feedback: [],
  pull_requests: [],
  events,
});

test("durations, costs and tokens are formatted compactly with a dash for unknown", () => {
  expect(formatDuration(null)).toBe("-");
  expect(formatDuration(800)).toBe("0.8s");
  expect(formatDuration(65_000)).toBe("1m 5s");
  expect(formatDuration(3_725_000)).toBe("1h 2m");
  expect(formatCost(null)).toBe("-");
  expect(formatCost(25_000)).toBe("$0.0250");
  expect(formatTokens(null, null)).toBe("-");
  expect(formatTokens(1200, 300)).toBe("1,200 in / 300 out");
  expect(formatTokens(1200, null)).toBe("1,200 in / - out");
});

test("a finished stage shows its recorded usage", () => {
  const rows = stageRows(detailOf([stage("S1", "spec", "succeeded", usage())], []), 999_999);
  expect(rows).toEqual([
    {
      id: "S1",
      name: "spec",
      state: "succeeded",
      model: "claude-sonnet-5-5",
      agent: "claude",
      wallMs: 65_000,
      live: false,
      finished: true,
      estimated: false,
      inputTokens: 1200,
      outputTokens: 300,
      costMicrousd: 25_000,
    },
  ]);
});

test("a running stage shows live elapsed time from its latest stage-started event", () => {
  const events = [
    { ...ev(1, "stage-started"), stage_id: "S1", ts_ms: 1_000 },
    { ...ev(2, "stage-started"), stage_id: "S1", ts_ms: 4_000 },
    { ...ev(3, "stage-started"), stage_id: "S2", ts_ms: 2_000 },
  ];
  const rows = stageRows(detailOf([stage("S1", "implement", "running", null)], events), 10_000);
  expect(rows[0]).toMatchObject({ wallMs: 6_000, live: true, model: null, agent: null, costMicrousd: null });
});

test("a running stage without a start event has unknown wall time", () => {
  const rows = stageRows(detailOf([stage("S1", "implement", "running", null)], []), 10_000);
  expect(rows[0]).toMatchObject({ wallMs: null, live: true });
});

test("the job summary totals time, takes the cost from every run and lists the distinct models", () => {
  const stages = [
    stage("S1", "spec", "succeeded", usage()),
    stage("S2", "implement", "succeeded", usage({ model: "claude-opus", cost_microusd: 75_000, wall_ms: 5_000 })),
    stage("S3", "review", "succeeded", usage({ model: "claude-sonnet-5-5", cost_microusd: null, wall_ms: null })),
  ];
  const cost = { known: 1_200_000, unknown_runs: 2, estimated_runs: 0 };
  const detail = detailOf(stages, []);
  const summary = jobSummary({ ...detail, spend: { ...detail.spend, cost_microusd: cost } }, 0);
  expect(summary).toEqual({ wallMs: 70_000, cost, models: ["claude-opus", "claude-sonnet-5-5"] });
  expect(formatTotal(summary.cost, formatCost)).toBe("at least $1.2000, 2 runs unknown");
});

test("a sum is shown as the total only when every run is in it", () => {
  const show = (known: number | null, unknown_runs: number) => formatTotal({ known, unknown_runs, estimated_runs: 0 }, formatCost);
  expect(show(25_000, 0)).toBe("$0.0250");
  expect(show(25_000, 1)).toBe("at least $0.0250, 1 run unknown");
  expect(show(null, 3)).toBe("unknown");
  expect(show(null, 0)).toBe("-");
});

test("a finished run without counts reads unknown, a stage that has not run stays empty", () => {
  const unpriced = usage({ cost_microusd: null, input_tokens: null, output_tokens: null });
  const [done, waiting] = stageRows(
    detailOf([stage("S1", "spec", "succeeded", unpriced), stage("S2", "implement", "queued", null)], []),
    0,
  );
  expect([stageCost(done!), stageTokens(done!)]).toEqual(["unknown", "unknown"]);
  expect([stageCost(waiting!), stageTokens(waiting!)]).toEqual(["-", "-"]);
});

test("tool calls are read from tool-called events, tolerating odd payloads", () => {
  const events = [
    ev(1, "stage-started"),
    { ...ev(2, "tool-called", { name: "Read", summary: "/a.rs" }), stage_id: "S1" },
    ev(3, "tool-called", {}),
    ev(4, "tool-called", null),
  ];
  expect(toolCallsOf(events)).toEqual([
    { cursor: 2, ts_ms: 2, stage_id: "S1", name: "Read", summary: "/a.rs" },
    { cursor: 3, ts_ms: 3, stage_id: null, name: "?", summary: "" },
    { cursor: 4, ts_ms: 4, stage_id: null, name: "?", summary: "" },
  ]);
  expect(toolCallsOf([])).toEqual([]);
});

test("tool-called events are hidden unless shown or their family is filtered", () => {
  const events = [ev(1, "stage-started"), ev(2, "tool-called"), ev(3, "agent-finished")];
  expect(visibleEvents(events, new Set(), false).map((e) => e.cursor)).toEqual([1, 3]);
  expect(visibleEvents(events, new Set(), true).map((e) => e.cursor)).toEqual([1, 2, 3]);
  expect(visibleEvents(events, new Set(["tool"]), false).map((e) => e.cursor)).toEqual([2]);
  expect(visibleEvents(events, new Set(["stage"]), true).map((e) => e.cursor)).toEqual([1]);
});

test("artifact paths read as stage and file", () => {
  expect(labelArtifact("jobs/01M78/context.md")).toEqual({ stage: "job", file: "context.md", order: -1 });
  expect(labelArtifact("jobs/01M78/stages/1-disambiguate/handoff.md")).toEqual({ stage: "disambiguate", file: "handoff.md", order: 1 });
  expect(labelArtifact("jobs/01M78/stages/12-review/out/raw.jsonl")).toEqual({ stage: "review", file: "out/raw.jsonl", order: 12 });
  expect(labelArtifact("worktrees/pizza-delivery/01M78/docs/specs/01M78/spec.md").file).toBe("docs/specs/01M78/spec.md");
  expect(labelArtifact("odd.txt")).toEqual({ stage: "", file: "odd.txt", order: 0 });
});

test("topNavItems without push returns Jobs, Inbox, Events links in order", () => {
  expect(topNavItems({ canEnablePush: false })).toEqual([
    { kind: "link", text: "Jobs", href: "#/agent-workers/jobs" },
    { kind: "link", text: "Inbox", href: "#/agent-workers/inbox" },
    { kind: "link", text: "Events", href: "#/agent-workers/events" },
  ]);
});

test("topNavItems with push appends a trailing enable-push item", () => {
  const items = topNavItems({ canEnablePush: true });
  expect(items.slice(0, 3)).toEqual(topNavItems({ canEnablePush: false }));
  expect(items).toHaveLength(4);
  expect(items[3]).toEqual({ kind: "enable-push", text: "Enable notifications" });
});

test("topNavItems link hrefs round-trip through routeFromHash", () => {
  const links = topNavItems({ canEnablePush: true }).flatMap((i) => (i.kind === "link" ? [i] : []));
  expect(links).toHaveLength(TOP_NAV_ROUTES.length);
  links.forEach((item, i) => {
    const route = TOP_NAV_ROUTES[i]!;
    expect(item.href).toBe(hashFor(route));
    expect(routeFromHash(item.href)).toBe(route);
  });
});

test("problems list each failure, retry and fallback with its reason and stage", () => {
  const failed = { ...ev(3, "stage-failed", { reason: "worktree: boom" }), stage_id: "S1" };
  const events = [
    ev(1, "stage-started"),
    ev(2, "agent-fell-back", { agent: "agy", reason: "quota" }),
    failed,
    ev(4, "job-failed", { reason: "worktree: boom" }),
  ];
  const problems = problemsOf(detailOf([stage("S1", "disambiguate", "failed", null)], events));
  expect(problems.map((p) => [p.stage, p.kind, p.reason])).toEqual([
    ["-", "agent-fell-back", "agy: quota"],
    ["disambiguate", "stage-failed", "worktree: boom"],
    ["-", "job-failed", "worktree: boom"],
  ]);
});

test("a jobs list row links the latest pull request, none when there is none", () => {
  const pr = (url: string) => ({ url, state: "open" as const, reason: null, branch: null, ci_red: false });
  expect(prLinkOf(undefined)).toBeNull();
  expect(prLinkOf({ pull_requests: [] })).toBeNull();
  expect(prLinkOf({ pull_requests: [pr("https://x/pull/1"), pr("https://x/pull/2")] })).toBe("https://x/pull/2");
});

test("pull request state reads as one phrase", () => {
  const base = { url: "u", branch: null, ci_red: false };
  expect(prStateText({ ...base, state: "merged", reason: null })).toBe("merged");
  expect(prStateText({ ...base, state: "not-merged", reason: "policy", ci_red: true })).toBe(
    "not merged: policy, CI was red",
  );
});

const jobIn = (state: JobView["state"]) => ({ id: state, state }) as unknown as JobView;
const allStates = ["queued", "running", "waiting-for-quota", "needs-human", "completed", "failed", "cancelled"] as const;
const everyJob = allStates.map(jobIn);
const ids = (jobs: JobView[]) => jobs.map((j) => j.id);

test("visibleJobs hides finished jobs by default", () => {
  expect(ids(visibleJobs(everyJob, [], false))).toEqual(["queued", "running", "waiting-for-quota", "needs-human"]);
});

test("visibleJobs shows everything when finished jobs are enabled", () => {
  expect(visibleJobs(everyJob, [], true)).toEqual(everyJob);
});

test("an explicit finished state overrides the selector", () => {
  expect(ids(visibleJobs(everyJob, new Set(["completed"] as const), false))).toEqual(["completed"]);
});

test("a multi-state filter keeps only those states", () => {
  expect(ids(visibleJobs(everyJob, ["running", "failed"], false))).toEqual(["running", "failed"]);
});

test("visibleJobs handles empty input and no matches", () => {
  expect(visibleJobs([], [], false)).toEqual([]);
  expect(visibleJobs([jobIn("queued")], ["failed"], true)).toEqual([]);
});
