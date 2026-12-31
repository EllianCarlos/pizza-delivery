# Agents are compiled-in definitions behind a port

Status: accepted

The core follows ports and adapters. Each agent CLI is one `AgentDefinition` value in `pizza-delivery-core`, one module per agent, and the router and classifier ask it instead of matching on the agent kind. Definitions hold data and pure functions only; spawning the process stays in the binary crate. A struct with no default fields makes an incomplete definition a compile error, and one list declares `AdapterKind`, its definitions and the set the contract test runs over.

## Why

The answers about an agent (command, errors, capabilities, models) were spread over several files, so adding one meant finding every place that matched on its kind, and a missed place failed quietly.

## Considered

- A trait with one implementation per agent: the same completeness guarantee, with more ceremony for what is mostly data.
- Loading plugins at run time: out of scope, and it would give up the compile-time check.

## Consequences

- Adding an agent follows `docs/adding-an-agent.md`.
- Every agent is checked against output recorded from its real CLI.
- Definitions that need I/O beyond building arguments and reading output would need a second port in the binary crate.
