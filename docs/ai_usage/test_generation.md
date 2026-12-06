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


## Additional Steps

- Readme removed, hardness will use testcases and names are descriptive enough
