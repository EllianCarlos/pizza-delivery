# Code style

Patterns the code already follows. Match the module you are in.

## Core and edges

- Decisions are pure functions in `pizza-delivery-core`. The binary does the I/O and calls them.
- An effect the tests must replace sits behind a trait (`Store`, `Git`, `Agent`, `Env`, `Probe`, `Notifier`).
- Settings are read once, in `Config::from_lookup`, which takes the lookup function so tests pass their own. Defaults are named constants or literal fallbacks there.

## Types and errors

- A closed set is an enum with `as_str`, not a string.
- Errors: `thiserror` enums in the core, `anyhow` in the binary. Messages start lower case and name the offending value.
- Handle every `Result`; lints deny `unwrap`, `expect` and `panic`, tests included, so tests return `Result` and use `?`.
- New event and API fields are `Option` or defaulted, and skipped when empty.

## Tests

- Core: a `#[cfg(test)] mod tests` at the bottom of the file, pure inputs and outputs.
- Binary: `crates/pizza-delivery/tests/` drives the real binary through `harness/`; worker behaviour is in `src/worker/tests/`.
- A test name is a sentence about behaviour: `submit_returns_a_short_id_and_records_the_job_in_the_ledger`.

## Web

- Logic is pure functions in `web/src/*.ts` with a `*.test.ts` beside it (`bun test`); React components stay in the `.tsx` files.
- TypeScript is `strict`. Server shapes are imported from `web/src/generated/`, never retyped.

## Commits

`feat:`, `fix:`, `docs:` or `spec:`, then what changes for the user.
