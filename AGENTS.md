# AGENTS.md

Guidance for AI agents working in this repository.

## Project

`payments` is a streaming CSV payments processor written in Rust (edition 2024).
Core modules live in `src/`: `csv` (parsing), `models` (types), and `balances`
(account state). Design notes live in `docs/` (`spec.md`, `design.md`,
`decisions.md`) — read them before making architectural changes.

## Code style: simple and readable above all

Prefer boring, obvious code. The next reader matters more than the next change.

- **Keep it simple.** Choose the most direct solution that works. Cleverness,
  abstraction "for later", and speculative generality are liabilities.
- **Small functions, single purpose.** If a function does several things or
  needs paragraph comments to explain itself, split it.
- **Readable names.** Names should say what something is or does
  (`disputed_amount`, not `x2`). Avoid abbreviations unless they are standard
  domain terms.
- **Straight-line control flow.** Prefer early returns and `?` over deep
  nesting. Avoid flags and boolean parameters that change a function's meaning;
  if behavior differs, write two functions.
- **Comments explain why, not what.** The code should already say what it does.
  Use doc comments (`///`, `//!`) for public items — this crate denies
  `missing_docs`.
- **Don't repeat yourself — but don't over-merge.** Extract shared logic only
  when the duplication is genuinely identical; premature abstraction is worse
  than a little repetition.
- **Match the surrounding code.** Follow the naming, formatting, and patterns
  already used in a module before introducing anything new.

## Rust conventions in this crate

- No `unsafe` — it is forbidden crate-wide. Recoverable failures must be
  returned as errors (`Result`), never panicked; `unwrap`/`expect`/`panic!` are
  allowed only in tests (see `clippy.toml`).
- Every public item needs a doc comment, and public types implement `Debug`.
- Stream where the design streams: process CSV rows as they come rather than
  loading everything into memory.
- Keep types in `models`, parsing in `csv`, account state in `balances`.
- Run `cargo fmt`, `cargo clippy --all-targets`, and `cargo test` before
  finishing any change; the codebase should stay warning-free.

## When editing

- Make the smallest change that solves the problem. Don't reformat or refactor
  unrelated code in the same commit.
- Update `docs/decisions.md` or `docs/assumptions.md` if a change invalidates a
  recorded decision or assumption.
- Add or adjust tests for behavior you change; integration tests live in
  `tests/`, with fixtures under `tests/data`.
