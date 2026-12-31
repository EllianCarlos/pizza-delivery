import { expect, spyOn, test } from "bun:test";
import { renderToStaticMarkup } from "react-dom/server";
import { createApi } from "./api";
import type { JobDetailView } from "./generated/JobDetailView";
import type { Usage } from "./generated/Usage";
import { StageStatsTable } from "./InsightsPanel";
import { DetailPanel } from "./panels";

const unknown = { known: null, unknown_runs: 1, estimated_runs: 0 };
const partial = { known: 1_200_000, unknown_runs: 1, estimated_runs: 1 };

function renderMarkup(component: Parameters<typeof renderToStaticMarkup>[0]): string {
  // Cloudscape's layout effects are only used when mounting in the browser.
  const log = console.error.bind(console);
  const spy = spyOn(console, "error").mockImplementation((message, ...args) => {
    if (typeof message === "string" && message.startsWith("Warning: useLayoutEffect does nothing")) return;
    log(message, ...args);
  });
  try {
    return renderToStaticMarkup(component);
  } finally {
    spy.mockRestore();
  }
}

function visibleText(markup: string): string {
  return markup.replace(/<[^>]*>/g, " ").replace(/\s+/g, " ").trim();
}

function tableCells(markup: string): string[] {
  return Array.from(markup.matchAll(/<td\b[^>]*>(.*?)<\/td>/gs), ([, cell]) => visibleText(cell ?? ""));
}

test("the Insights table shows unknown tokens and qualifies partial estimated cost", () => {
  const markup = renderMarkup(<StageStatsTable stages={[{
    stage: "implement", agent: "opencode", runs: 2, total_ms: 0, avg_ms: 0, max_ms: 0,
    tokens: unknown, cost_microusd: partial,
  }]} />);

  const cells = tableCells(markup);
  expect(cells).toContain("unknown");
  expect(cells).toContain("at least $1.2000, 1 run unknown, 1 run estimated");
});

test("job detail qualifies estimated cost and marks missing stage usage", () => {
  const usage: Usage = {
    agent: "opencode", model: null, quality: "estimated", candidate_position: null,
    input_tokens: 40, output_tokens: null, cost_microusd: null, wall_ms: null,
    fresh_input_tokens: 40, cache_read_tokens: null, cache_write_tokens: null, reasoning_tokens: null,
  };
  const detail: JobDetailView = {
    job: { id: "j1", short_id: "j1", state: "failed", prompt: "Do the work", submitted_at_ms: 0 },
    plan: { stages: [] },
    stages: [{ id: "s1", n: 1, name: "implement", state: "failed", attempt: 1, usage }],
    spend: { tokens: unknown, cost_microusd: partial },
    events: [], feedback: [], pull_requests: [],
  };
  const markup = renderMarkup(<DetailPanel detail={detail} api={createApi()} onChanged={() => {}} />);

  expect(visibleText(markup)).toContain("at least $1.2000, 1 run unknown, 1 run estimated");
  const cells = tableCells(markup);
  expect(cells).toContain("40 in / unknown out (estimated)");
  expect(cells).toContain("unknown");
});
