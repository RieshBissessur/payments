# Test generation

## Prompt

Look at @docs/design.md  and lets generate input and output test data in @tests/data/  as csvs for test cases for some test driven development. We would like to test invalid csv parsing, transaction formating, transactions ordering , transaction application via csv in and out verifcations, each pair can be a discrete test case

## Result

Done — `tests/data/` now holds **33 input/expected pairs** plus a `README.md` documenting the contract. Here's the layout:

| Group | Cases | What each pair pins down |
|---|---|---|
| `invalid_*` (11) | `unknown_type`, `amount_not_numeric`, `amount_precision`, `amount_negative`, `field_count`, `ids_not_numeric`, `client_overflow`, `duplicate_tx_id`, `withdrawal_no_account`, `withdrawal_insufficient_funds`, `dispute_other_client_tx` | Bad rows are skipped, the rest of the stream still applies — every expected output mixes skipped and processed rows |
| `format_*` (6) | `whitespace_padding`, `decimal_precision`, `amount_canonical_output`, `dispute_rows_no_amount`, `blank_lines_skipped`, `header_only` | Whitespace tolerance, 4-dp precision, trailing-zero trimming on output, 3-field dispute rows, header-only in → header-only out |
| `order_*` (7) | `output_clients_sorted`, `dispute_before_deposit`, `resolve_before_dispute`, `chargeback_before_dispute`, `dispute_twice`, `resolve_twice`, `resolve_after_chargeback` | B-Tree client ordering with unsorted input; state-machine transitions from the mermaid diagram |
| `apply_*` (9) | `deposits_accumulate`, `withdrawal_success`, `dispute_holds_funds`, `dispute_resolve_cycle`, `chargeback_deposit_locks`, `chargeback_withdrawal_returns_funds`, `locked_ignores_new_transactions`, `multiple_disputes_held_accumulates`, `mixed_end_to_end` | Full CSV in → CSV out verification, ending with an integration scenario touching every transaction type |

A Rust test harness can iterate with `include_str!` over globbed `tests/data/*.input.csv` stems, or you can drive it through the binary. Want me to sketch the parameterized test harness in `tests/` next?

## Prompt

roll the edge cases into  the  into a single test suite , also we have no tests testing the actual CLI lets add some to the integration  and ensure this also runs on the CI 

## Result

CI pins --test fixtures, so I'll consolidate everything into one tests/integration.rs suite (fixture replay + edge cases + new CLI tests) and update CI, README accordingly. First the merged suite:

Single integration suite
tests/integration.rs (new) — one test binary with three organized modules:
fixtures — the existing fixture harness (byte-exact balances + optional *.expected.log skip-reason pinning), unchanged behavior
edge_cases — the 6 malformed/missed-transaction tests (balances and skip log), moved over as-is
cli — 6 new tests driving the real binary via CARGO_BIN_EXE_payments:
success path: exit 0, balances on stdout, empty stderr
no arguments → exit 2, usage: payments <tx.csv> on stderr
extra arguments → exit 2 with usage
missing file → exit 1, error: could not open input file… on stderr, empty stdout
rejected rows → logged to stderr while stdout stays clean (exit 0)
case-insensitive input end-to-end (DEPOSIT/dIsPuTe/ChArGeBaCk → locked account)
Deleted tests/edge_cases.rs and tests/fixtures.rs — everything lives in the one suite now.
CI
.github/workflows/ci.yml: the integration step now runs cargo test --test integration (the exact command verified above).


## Additional Steps

- Readme removed, hardness will use testcases and names are descriptive enough
