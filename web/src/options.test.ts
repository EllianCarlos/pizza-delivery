import { expect, test } from "bun:test";
import {
  buildOptions,
  emptyOptionFields,
  MODEL_SUGGESTIONS,
  modelSuggestionGroups,
  RECOMMENDED_MODELS,
} from "./options";

test("collapsed or empty groups send no options", () => {
  expect(buildOptions(emptyOptionFields)).toBeUndefined();
  expect(buildOptions({ ...emptyOptionFields, template: "report" })).toBeUndefined();
  expect(buildOptions({ ...emptyOptionFields, open: true })).toBeUndefined();
});

test("filled fields become typed, trimmed options", () => {
  expect(
    buildOptions({
      open: true,
      template: "bug-fix",
      reportOnly: true,
      maxStages: " 3 ",
      contextHint: "  auth path ",
      riskFlags: "production, secrets,, ",
      model: " haiku ",
    }),
  ).toEqual({
    template: "bug-fix",
    report_only: true,
    max_stages: 3,
    context_hint: "auth path",
    risk_flags: ["production", "secrets"],
    model: "haiku",
  });
});

test("a non-numeric count is rejected before sending", () => {
  expect(() => buildOptions({ ...emptyOptionFields, open: true, maxStages: "abc" })).toThrow("whole number");
});

test("model suggestions are unique, non-empty and accepted by the option builder", () => {
  const values = MODEL_SUGGESTIONS.map((s) => s.value);
  expect(new Set(values).size).toBe(values.length);
  for (const model of values) {
    expect(model).not.toBe("");
    expect(buildOptions({ ...emptyOptionFields, open: true, model })).toEqual({ model });
  }
});

test("model suggestions cover Claude names, aliases, agent pins and per-stage entries", () => {
  const values = MODEL_SUGGESTIONS.map((s) => s.value);
  for (const v of ["haiku", "sonnet", "opus", "fast", "balanced", "deep"]) expect(values).toContain(v);
  expect(values.some((v) => /^agy:/.test(v))).toBe(true);
  expect(values.some((v) => /^implement=/.test(v))).toBe(true);
});

test("recommended models exist in the suggestions and lead the dropdown without duplicates", () => {
  const values = MODEL_SUGGESTIONS.map((s) => s.value);
  for (const v of RECOMMENDED_MODELS) expect(values).toContain(v);
  const groups = modelSuggestionGroups();
  expect(groups[0]!.label).toBe("Recommended");
  expect(groups[0]!.options.map((o) => o.value)).toEqual([...RECOMMENDED_MODELS]);
  const shown = groups.flatMap((g) => g.options.map((o) => o.value));
  expect(shown.sort()).toEqual([...values].sort());
});

test("per-stage suggestions only name real stages and carry at most one default", () => {
  const stages = ["triage", "disambiguate", "spec", "investigate", "act", "implement", "fix", "review", "memorize"];
  for (const { value } of MODEL_SUGGESTIONS) {
    const entries = value.split(",");
    expect(entries.filter((e) => !e.includes("=")).length).toBeLessThanOrEqual(1);
    for (const e of entries.filter((e) => e.includes("="))) expect(stages).toContain(e.split("=")[0]!);
  }
});
