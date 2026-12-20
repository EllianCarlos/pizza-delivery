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
  { value: "claude-opus-5-5", description: "Claude: pinned Opus 5.5" },
  { value: "claude-sonnet-5-5", description: "Claude: pinned Sonnet 5.5" },
  { value: "claude-haiku-5-5", description: "Claude: pinned Haiku 5.5" },
  { value: "agy:gemini-4-neon-low", description: "Agent pin: agy on Gemini Neon (low)" },
  { value: "agy:gemini-4-neon-medium", description: "Agent pin: agy on Gemini Neon (medium)" },
  { value: "agy:gemini-4-neon-high", description: "Agent pin: agy on Gemini Neon (high)" },
  { value: "agy:gemini-4-neon-xhigh", description: "Agent pin: agy on Gemini Neon (xhigh)" },
  { value: "agy:gemini-4-carbon-low", description: "Agent pin: agy on Gemini Carbon (low)" },
  { value: "agy:gemini-4-carbon-medium", description: "Agent pin: agy on Gemini Carbon (medium)" },
  { value: "agy:gemini-4-carbon-high", description: "Agent pin: agy on Gemini Carbon (high)" },
  { value: "agy:gemini-4-hydrogen-low", description: "Agent pin: agy on Gemini Hydrogen (low)" },
  { value: "agy:gemini-4-hydrogen-medium", description: "Agent pin: agy on Gemini Hydrogen (medium)" },
  { value: "agy:gemini-4-hydrogen-high", description: "Agent pin: agy on Gemini Hydrogen (high)" },
  { value: "agy:gemini-4-hydrogen-xhigh", description: "Agent pin: agy on Gemini Hydrogen (xhigh)" },
  { value: "agy:gemini-helium-low", description: "Agent pin: agy on Gemini Helium (low)" },
  { value: "agy:gemini-helium-medium", description: "Agent pin: agy on Gemini Helium (medium)" },
  { value: "agy:gemini-helium-high", description: "Agent pin: agy on Gemini Helium (high)" },
  { value: "agy:gemini-helium-xhigh", description: "Agent pin: agy on Gemini Helium (xhigh)" },
  { value: "agy:gemini-pro-orchestrator-neon", description: "Agent pin: agy orchestrator (Neon)" },
  { value: "agy:gemini-pro-orchestrator", description: "Agent pin: agy orchestrator (Carbon)" },
  { value: "agy:claude-opus-5-5-low", description: "Agent pin: agy on Claude Opus 5.5 (low)" },
  { value: "agy:claude-opus-5-5-medium", description: "Agent pin: agy on Claude Opus 5.5 (medium)" },
  { value: "agy:claude-opus-5-5-high", description: "Agent pin: agy on Claude Opus 5.5 (high)" },
  { value: "agy:claude-sonnet-5-5-low", description: "Agent pin: agy on Claude Sonnet 5.5 (low)" },
  { value: "agy:claude-sonnet-5-5-medium", description: "Agent pin: agy on Claude Sonnet 5.5 (medium)" },
  { value: "agy:claude-sonnet-5-5-high", description: "Agent pin: agy on Claude Sonnet 5.5 (high)" },
  { value: "opencode:google/gemini-3.8-flash", description: "Agent pin: opencode on Google gemini-3.8-flash" },
  { value: "opencode:google/gemini-3.6-flash", description: "Agent pin: opencode on Google gemini-3.6-flash" },
  { value: "opencode:google/gemini-3.1-pro-preview", description: "Agent pin: opencode on Google gemini-3.1-pro-preview" },
  { value: "opencode:google/gemini-flash-latest", description: "Agent pin: opencode on Google gemini-flash-latest" },
  { value: "opencode:google/gemini-pro-latest", description: "Agent pin: opencode on Google gemini-pro-latest" },
  { value: "opencode:opencode/deepseek-v4.1-flash-free", description: "Agent pin: opencode free model deepseek-v4.1-flash-free" },
  { value: "opencode:opencode/flint-v1.1-free", description: "Agent pin: opencode free model flint-v1.1-free" },
  { value: "opencode:opencode/hy4-flash-free", description: "Agent pin: opencode free model hy4-flash-free" },
  { value: "opencode:opencode/iceman-free", description: "Agent pin: opencode free model iceman-free" },
  { value: "opencode:opencode/mimo-v2.6-flash-free", description: "Agent pin: opencode free model mimo-v2.6-flash-free" },
  { value: "opencode:opencode/muse-ember-1.1-free", description: "Agent pin: opencode free model muse-ember-1.1-free" },
  { value: "opencode:opencode/nemotron-3.5-super-vl-free", description: "Agent pin: opencode free model nemotron-3.5-super-vl-free" },
  { value: "opencode:opencode/subq-savant-1.4-free", description: "Agent pin: opencode free model subq-savant-1.4-free" },
  { value: "opencode:opencode/big-pickle", description: "Agent pin: opencode free model big-pickle" },
  { value: "opencode:ollama/qwen3.5:4b", description: "Agent pin: opencode on local Ollama qwen3.5:4b" },
  { value: "opencode:ollama/qwen2.5-coder:3b", description: "Agent pin: opencode on local Ollama qwen2.5-coder:3b" },
  { value: "opencode:ollama/lfm2.5:8b", description: "Agent pin: opencode on local Ollama lfm2.5:8b" },
  {
    value: "implement=opencode:opencode/deepseek-v4.1-flash-free",
    description: "Per stage: opencode free model implements; the rest uses routing",
  },
  { value: "review=claude:opus", description: "Per stage: Claude Opus reviews; the rest uses routing" },
  { value: "triage=agy:gemini-4-hydrogen-low", description: "Per stage: agy triages on a cheap model" },
  {
    value: "implement=sonnet,review=opus",
    description: "Combined: Sonnet implements, Opus reviews",
  },
  { value: "triage=fast", description: "Per stage: cheap model triages" },
  { value: "disambiguate=balanced", description: "Per stage: everyday model disambiguates" },
  { value: "spec=deep", description: "Per stage: strongest model writes the spec" },
  { value: "investigate=deep", description: "Per stage: strongest model investigates" },
  { value: "act=balanced", description: "Per stage: everyday model acts" },
  { value: "implement=balanced", description: "Per stage: everyday model implements" },
  { value: "fix=sonnet", description: "Per stage: Sonnet fixes review findings" },
  { value: "review=deep", description: "Per stage: strongest model reviews" },
  { value: "memorize=fast", description: "Per stage: cheap model memorizes" },
  { value: "balanced,review=deep", description: "Combined: everyday models, strongest reviews" },
  { value: "fast,spec=deep,review=deep", description: "Combined: cheap models, strongest spec and review" },
  {
    value: "balanced,implement=opencode:opencode/deepseek-v4.1-flash-free,review=opus",
    description: "Combined: free model implements, Opus reviews, the rest everyday",
  },
];

/** Suggestions worth reaching for first; shown as their own group in the dropdown. */
export const RECOMMENDED_MODELS: readonly string[] = [
  "balanced",
  "fast",
  "deep",
  "haiku",
  "sonnet",
  "opus",
  "balanced,review=deep",
  "implement=sonnet,review=opus",
  "implement=opencode:opencode/deepseek-v4.1-flash-free",
];

/** Dropdown groups: the recommended set first, then every other suggestion once. */
export function modelSuggestionGroups(): {
  label: string;
  options: { value: string; description: string }[];
}[] {
  const byValue = new Map(MODEL_SUGGESTIONS.map((s) => [s.value, s]));
  const recommended = RECOMMENDED_MODELS.flatMap((v) => byValue.get(v) ?? []);
  const rest = MODEL_SUGGESTIONS.filter((s) => !RECOMMENDED_MODELS.includes(s.value));
  return [
    { label: "Recommended", options: recommended },
    { label: "All models", options: rest },
  ];
}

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
