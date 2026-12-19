/** Wire shape of the optional "Additional Parameters" (core `TriageOptions`). */
export type TemplateName = "full-feature" | "bug-fix" | "investigate" | "report" | "action";

export interface TriageOptions {
  template?: TemplateName;
  report_only?: boolean;
  max_stages?: number;
  context_hint?: string;
  risk_flags?: string[];
  model?: string;
}

export interface OptionFields {
  open: boolean;
  template: "" | TemplateName;
  reportOnly: boolean;
  maxStages: string;
  contextHint: string;
  riskFlags: string;
  model: string;
}

export const emptyOptionFields: OptionFields = {
  open: false,
  template: "",
  reportOnly: false,
  maxStages: "",
  contextHint: "",
  riskFlags: "",
  model: "",
};

/**
 * Suggestions for the job model. Claude names reach Claude only, aliases map
 * to a model per agent (routing file), `agent:model` pins one agent, and a
 * `stage=` entry puts that agent first for one stage; entries combine with
 * commas. Any other value can still be typed.
 */
export const MODEL_SUGGESTIONS: { value: string; description: string }[] = [
  { value: "haiku", description: "Claude: cheapest; default for triage and memorize" },
  { value: "sonnet", description: "Claude: default for disambiguate, spec, implement, fix and review" },
  { value: "opus", description: "Claude: hard or risky jobs" },
  { value: "fast", description: "Alias: each agent's cheap model" },
  { value: "balanced", description: "Alias: each agent's everyday model" },
  { value: "deep", description: "Alias: each agent's strongest model" },
  { value: "agy:gemini-4-hydrogen-medium", description: "Agent pin: agy on this model" },
  { value: "opencode:opencode/deepseek-v4.1-flash-free", description: "Agent pin: opencode free model" },
  {
    value: "implement=opencode:opencode/deepseek-v4.1-flash-free",
    description: "Per stage: opencode free model implements; the rest uses routing",
  },
];

/**
 * Form fields to the `options` request key. Undefined when the group is
 * collapsed or every field is empty, so the request is identical to one
 * without options. Range and format checks stay with the server; only a
 * non-integer count is rejected here because it cannot be sent as a number.
 */
export function buildOptions(f: OptionFields): TriageOptions | undefined {
  if (!f.open) return undefined;
  const options: TriageOptions = {};
  if (f.template) options.template = f.template;
  if (f.reportOnly) options.report_only = true;
  const max = f.maxStages.trim();
  if (max !== "") {
    if (!/^\d+$/.test(max)) throw new Error("Max stages must be a whole number");
    options.max_stages = Number(max);
  }
  const hint = f.contextHint.trim();
  if (hint !== "") options.context_hint = hint;
  const flags = f.riskFlags
    .split(",")
    .map((x) => x.trim())
    .filter((x) => x !== "");
  if (flags.length > 0) options.risk_flags = flags;
  const model = f.model.trim();
  if (model !== "") options.model = model;
  return Object.keys(options).length > 0 ? options : undefined;
}
