# Cleanup

## Prompt

Update readme on usage and reference all other documents for easy reference. Add a github action to build the exe, run the unit tests then run the integration tests

## Response

Both files are in place.

README.md — rewritten
Usage: payments <transactions.csv>, what goes to stdout (balances CSV) vs stderr (skip reasons, errors), exit codes 0/1/2, and a worked example (deposit → dispute → chargeback → 1,0,0,0,true).
Building and testing: cargo build --release (binary at target/release/payments), plus the split commands cargo test --lib (unit) and cargo test --test fixtures (integration) — both verified locally: 97 unit, 1 integration.
CI: one line pointing at the new workflow.
Documentation: a table indexing every doc — spec.md, design.md, decisions.md, assumptions.md, and all four docs/ai_usage/* guides with one-line descriptions.
The original Development section (git hook install, pre-commit behaviour) is preserved verbatim.
.github/workflows/ci.yml — new
on:
  push:
    branches: [master]
  pull_request:

jobs:
  build-and-test:
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - uses: Swatinem/rust-cache@v2        # cache ~/.cargo for faster runs
      - run: cargo build --release          # build the exe
      - run: cargo test --lib               # unit tests
      - run: cargo test --test fixtures     # integration tests
Runs on every push to master and on pull requests, with CARGO_TERM_COLOR: always for readable logs.

## Prompt

refrencce the other markdown files in @docs/ai_usage/general.md 

## Response

docs/ai_usage/general.md now indexes all four sibling logs:

Link table right under the title: test_generation.md, spec_generation.md, spec_implementation.md, cleanup.md.
Each phase section keeps your one-line description and gains a Full log: link to its markdown file.
Added a matching Cleanup section ("Review the working solution for anything that can be removed or simplified") since cleanup.md is the fourth file in the folder and had no entry.
Your Setup section and wording were left untouched. All links are relative (same folder), so they resolve on GitHub regardless of where the repo is cloned.
