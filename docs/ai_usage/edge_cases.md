# Edgecases


## Prompt

Lets look at handling edge cases  by expanding out unit tests  for and intergration tests. I want to look at  more fully tested cases. I want to ensure we have full tests with multiple customers deposits and withdrawal dispute and charge backs, intergration tests for where balances would go into negative because a transaction was missed/malformed and expand for unit tests for bad data coming in from a csv with the data being in the headers, having extra rows, not being the correct types etc

## Response

Now let me study the repo's existing test conventions and fixture structure.

Unit tests for balances are already thorough. Let me examine src/csv.rs and its tests to find the parsing gaps the user described (bad headers, wrong types, extra rows), plus the spec's skip-reason semantics.

I now have the full picture. Existing coverage is strong on single-client apply paths; the gaps match what you described:

csv unit tests: header-like rows (uppercase, reordered, extra/missing columns), data in column-name positions, trailing/extra fields, decimal/negative IDs, quoted rows — mostly untested.
balances unit tests: no multi-customer interleaving/isolation tests, and no exact-boundary withdrawal test.
Integration: no tests where a malformed/missed transaction causes downstream rejections (and balances must stay non-negative), and no multi-customer end-to-end fixture.
Let me add them, starting with the CSV unit tests:

Now the multi-customer unit tests for balances:

Now the integration test file with the missed/malformed-transaction and multi-customer scenarios:

Now let me add fixture pairs for the existing fixture-driven integration harness, generating the expected output from the real binary:

Both fixture outputs match my hand-computed expectations exactly. Now running the full suite:

All 6 integration tests pass. Now the full suite plus formatting:

All green. One note — there's an untracked docs/ai_usage/edgecases.md I didn't create. Let me check what it is:

That's an empty stub (# Edgecases) — likely yours, so I've left it untouched.

Summary
src/csv/tests.rs: 18 new tests (unit) — malformed and header-shaped rows: uppercase/reordered/extra-column/missing-column headers treated as data, column names in data positions, trailing empty fields, thousands-separated amounts, empty amounts, case-sensitive types, negative/decimal clients, decimal tx ids, fully-quoted rows, empty and whitespace-only inputs.
src/balances/tests.rs: 3 new tests (unit) — multi-customer isolation (a rejected cross-client dispute never touches the other client), interleaved 3-client deposits/withdrawals/dispute/chargeback/lock, and the exact-available withdrawal boundary.
tests/edge_cases.rs: 6 new tests (integration) — asserting both the balances CSV and the skip log:
a skipped deposit means the withdrawal fails with unknown_client instead of driving balances negative
a skipped deposit can't be disputed/charged back (unknown_tx ×3, nothing locked)
a skipped dispute never locks the account (not_disputed ×2, funds stay spendable)
oversized withdrawals are rejected (insufficient_funds), balances reach zero but never below
3-customer end-to-end lifecycle with a chargeback lock and an insufficient-funds skip
one client's malformed rows leave the other client untouched
tests/data/: 2 new fixture pairs picked up automatically by the fixture harness — apply_multiple_customers_lifecycle and apply_withdrawals_cannot_exceed_available (expected outputs verified by hand before generating).
Result: 117 unit + 6 integration + 1 fixture (now 40 pairs) passed, 0 failed. cargo fmt --check clean. Production code untouched — every expectation held against the existing implementation.

Not tested: non-UTF-8 input bytes (the lossy conversion path) and BOM-prefixed files — both need deliberate fixture design; say the word if you want them. The docs/ai_usage/edgecases.md stub is uncommitted and unmodified.

Everything is uncommitted for your review — no commit or push has been made.

## Prompt

Lets also add tests where input csv has case differences and update the parser to be case insensitive. Also lets make make sure we have tests that assert when a transaction is skipped it is skipped for the correct reason. Integration tests will not pick this up as only the balances are asserted on . Lets also ensure we handle new line or byte order makers and other possible  invisible csv items correctly with unit tests for tests being parsed 

## Response

Production change (2 small edits in src/csv.rs):

parse_transaction_kind now matches case-insensitively (to_ascii_lowercase) while errors still report the original casing — so DEPOSIT, dIsPuTe all parse, and TRANSFER still logs invalid_unknown_type: TRANSFER.
is_header is now case-insensitive (eq_ignore_ascii_case), so TYPE,CLIENT,TX,AMOUNT at row 1 is skipped as a header instead of erroring. Header detection still applies only to row 1 — later header-shaped rows remain data rows (pinned by test).
Skip-reason assertions (the integration gap you flagged):

tests/fixtures.rs now also compares the skip log against an optional *.expected.log next to each fixture — balances CSV and exact reasons, row by row.
New fixture apply_malformed_rows_report_reasons pins six distinct reasons: invalid_amount_not_numeric, invalid_ids_not_numeric, invalid_unknown_type, invalid_field_count, duplicate, insufficient_funds (verified against real output before writing).
Expected logs also added for apply_multiple_customers_lifecycle and apply_withdrawals_cannot_exceed_available.
New unit tests in src/csv/tests.rs (16 added, 2 rewritten for the new case-insensitive behavior):

Case: uppercase/mixed kinds for all five types, uppercase and mixed-case headers, original-casing error reporting, uppercase header after row 1 treated as data.
Invisible characters (empirically verified first — the csv crate already strips BOMs and Unicode trim handles NBSP, so these pin behavior): UTF-8 BOM before header/before data/BOM-only file, CRLF, lone CR, missing trailing newline, NBSP-padded fields and header, and zero-width space rejected with a clear reason rather than silently accepted.
Added a process_output helper so these tests assert both balances and log.
Result: 133 unit + 6 integration + 1 fixture test (41 pairs, 3 with pinned logs) passed, 0 failed. cargo fmt clean, clippy clean with -D warnings.

Two of my new tests failed on first run — both were mistakes in my test inputs (a chargeback without its dispute; expecting a client error where the type error is correct), not parser bugs; fixed without weakening any assertion.

Not covered: other Unicode whitespace variants beyond NBSP (e.g. thin space U+2009 is non-ASCII whitespace and would be rejected like ZWSP — the ZWSP test documents that posture). The docs/ai_usage/edgecases.md stub is still yours and untouched.

Changes are in the working tree for your review — say the word when you want them committed.


## Prompt

Can asset on the Skip reasons in the intergration tests

## Response

1. Skip logs for all 41 fixtures
Every .input.csv now has a matching .expected.log — 25 non-empty, 16 empty (nothing rejected). I verified each log by hand against the spec's rule table (§6 semantics, §10.2/§10.3 precedence, the rejected-orderings list) before writing, using the binary output only as a cross-check. All 41 matched, including the subtle ones:

order_resolve_after_chargeback → unknown_tx, not locked (chargeback removed the tx from history)
invalid_withdrawal_no_account → dispute-class rows report unknown_tx before any account/locked check
order_idempotent_resent → three duplicate rows even with different amounts and kinds
invalid_dispute_other_client_tx → wrong_client for dispute and resolve and chargeback (ownership precedes state)

2. Mandatory log comparison
tests/integration.rs — the fixture harness no longer skips when a log is missing: a missing .expected.log is reported as a failure ("every fixture must pin its skip log"), so a new fixture cannot skip reason-pinning.

3. README
Updated to state every fixture pins its log.

Result: 137 unit + 14 integration passed; fmt, clippy -D warnings, rustdoc clean.
