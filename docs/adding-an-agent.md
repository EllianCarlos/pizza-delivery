# Adding an agent

Each agent CLI is one `AgentDefinition` in `crates/pizza-delivery-core/src/agents/`. The rest of the code asks the definition and never matches on `AdapterKind`.

1. Record real output from the CLI in `docs/fixtures/<name>/`: `<case>.stdout.<ext>`, `<case>.stderr.txt` and `<case>.exitcode`. The contract test requires at least one successful run (exit code 0) and one failed one. Remove private text and secrets first.
2. Add a module `agents/<name>.rs` with a `DEFINITION` constant. `opencode.rs` is the shortest example to copy.
3. In `agents/mod.rs`, add `mod <name>;` and one line, `Variant => <name>,`, to the `agents!` list. `<name>` is also the `adapter` value in the routing file, so it must equal the variant in kebab case.
4. Run `cargo test -p pizza-delivery-core agents::`. A missing field does not compile. The contract test fails on a missing recording, a recording whose exit code disagrees with the classification, a command that drops the prompt or the model, or inconsistent data.
5. Declare the agent in the owner's routing file under `[agents.<name>]` and add it to a `chain`. Run `pizza-delivery routing check`.
6. Mention it in the Routing section of the README.

## What the definition holds

| Field | Meaning |
| --- | --- |
| `name` | The `adapter` value in the routing file, and the fixtures directory. |
| `capabilities` | What stages may require: skills, resume, subagents, structured quota. |
| `command` | Arguments for one headless run of a prompt, on a model when given. |
| `usage` | `Parsed` when `classify` reads token counts, else `Unknown`. The contract test checks that a parsed agent shows tokens in its successful recordings and an unknown one reports none. |
| `mcp_config_flag` | Flag that takes the MCP config file, if the CLI has one. |
| `classify` | Reads a finished run: usage, session id, quota state and errors. A CLI whose output says nothing structured about failures uses `reactive::classify` with its own rules, and adds its own usage reading on top. |
| `models` | How to list models, which bare job `model` names it runs, its default per stage, and whether the model decider's pick applies. |
| `triage_hint` | When triage should choose it. **Not used yet.** |
| `suitable_stages` | Stages it suits. **Not used by triage or the router yet.** |
| `limits` | The spend cap flag, if the CLI enforces one, and stages the router never gives it. |
| `sandbox` | Home paths and hosts the CLI needs. **Not applied yet**, and not verified in a sandbox. |

Names of particular models in the web form (`web/src/options.ts`) are suggestions, not part of a definition. The built-in `claude` agent, the triage runner and the `fast`, `balanced` and `deep` aliases still name Claude as the default agent.

## Token usage

`Usage` splits input into fresh, cache write and cache read, and gives output, the reasoning part of it, and cost. `input_tokens` is all input and `output_tokens` all output. A count the CLI does not report stays unset, which means unknown, never zero. `quality` says whether the counts were reported by the agent, estimated from partial output, or are unknown.

| Agent | What the counts mean |
| --- | --- |
| claude | The last `modelUsage`, a running total over every `result` line, subagents included. Without it, every `result.usage` added up; without a result, the messages (estimated). |
| agy | `cache_read_tokens` is beside `input_tokens`; `thinking_tokens` is part of `output_tokens`. No cache write or cost. |
| opencode | Every `step_finish` added up; `reasoning` and the cache counts are beside `input` and `output`. A cost of 0 means no price: unknown. |
| hermes | Unknown. |

A run cut off before its closing step (opencode) is marked estimated. After a parser fix, `pizza-delivery backfill-usage` reads saved output again and records `usage-backfilled` events. Old events are not edited, and a second run adds nothing. Runs that saved no output (memorize and triage runs from before they were recorded, and runs that never finished) stay unknown.
