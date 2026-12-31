---
id: lean-sessions
title: Agents load only what a stage needs
blocked_by: [real-usage]
phase: Less waste
status: ready-for-agent
---

**What to build:** Claude stages skip personal plugins, servers and skills.

## Context

**Why:** Claude stages load the owner's whole setup: median 277 tools, 50 MCP servers, 122 skills, 11 plugins; first turn median 51k tokens. The repeated base is 74% of Claude input tokens.

**Decided:** Each stage declares tools, skills and MCP servers; record first-turn size; target median under 25k; test reachability first. engram and mnemon must still work. The CLI has `--strict-mcp-config`, `--setting-sources`, `--tools`, `--bare`.

**Starting points** (as of 1302039) (core = `crates/pizza-delivery-core/src`, bin = `crates/pizza-delivery/src`): `argv` in bin/agent.rs (passes no isolation flags); `claude_command` config and bin/worker/stage.rs `try_candidate`; `of_type`, `usage_of` in core/claude.rs for the init and usage lines.

**Not in this ticket:** Usage accuracy: `real-usage`. On-demand skills: `skills-on-demand`. Stage declarations: `workflow-definitions`.

**Read more:** spec.md "Less waste", "The loop, step by step".

## Acceptance criteria

- [ ] First-turn context is recorded for each run
- [ ] The measured change is reported against the 51k baseline
- [ ] engram and mnemon still work
- [ ] The median first turn is under 25k tokens, or the report shows what prevents it
