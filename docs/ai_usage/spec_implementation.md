# Spec implmentation

## Prompt

Look @docs/spec.md  and lets begin to outline the structure of this processor,  First we will work on data in and out. Use @rust-code  for writing code. 

Create csv.rs mod that will read stream transactions to be processed. balances.rs mod that will handling keeping user balances,  deposit and withdrawal history and models.rs mod that will hold csv stucts  for serialisations, transactions type enums,  user balance and transactions structs. We will do scaffolds with just the structs.  and high level functions for deserialising transactions struct items, streaming the csv rows, writing the out put balances and handling transactions once mapped no need for implementations. Also add the lib.rs to the project after these modules are created

If specifications are unclear revert back  for clarification

## Response

I'll start by reading the spec and exploring the project structure.

I've read the spec and repo conventions. The overall shape is clear, but three decisions affect the scaffolds, so I want to confirm them before writing code.

Scaffolded the data-in/data-out layer and added the library target.

Files added/changed
File	Contents
src/models.rs	Amount, ClientId, TransactionId aliases; TransactionKind and LedgerKind enums; Transaction, TransactionRow, Account, HistoryEntry, and BalanceRow structs.
src/csv.rs	TransactionStream<R>, stream_transactions, next_row, deserialize_transaction, write_balances, plus StreamError, ParseError, OutputError, and RowOutcome.
src/balances.rs	Balances state (BTreeMap accounts, HashMap history, HashSet seen IDs), apply, and read-only accessors. ApplyError covers duplicate IDs, locking, unknown accounts/transactions, ownership, dispute state, funds, and overflow.
src/lib.rs	Crate docs, #![forbid(unsafe_code)], and the three public modules.
Cargo.toml / Cargo.lock	Added csv = "1" and serde with derive.
Public structure
Input rows deserialize into TransactionRow via serde, including 3-field dispute rows (amount: None).
stream_transactions(reader) configures the CSV reader with no automatic header, flexible field counts, and trimmed fields.
TransactionStream::next_row() is set up to return RowOutcome::Transaction or RowOutcome::Rejected.
Balances::apply(&Transaction) is the post-mapping handler.
write_balances(writer, &Balances) owns output serialisation.
All unimplemented high-level paths return explicit NotImplemented errors, so the repo's todo/unimplemented/panic lints remain clean.
Decisions applied
Transaction IDs are u32, client IDs u16, amounts i64 fixed-point scale 4.
BalanceRow holds money as String so the writer can emit canonical trimmed decimals like 1.5.
The external csv crate is aliased as csv_crate inside src/csv.rs to avoid the module-name collision.
Verification
cargo fmt --all -- --check     ✓
cargo clippy --all-targets --all-features -- -D warnings  ✓
cargo test                     ✓
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps  ✓
No commit or push made. Next step would be implementing deserialize_transaction and next_row (validation + header/blank-line handling), then Balances::apply and write_balances.


## Manual Corrections

Csv streaming abstractions added probably not needed for a simple solution like this, To many unneeded functions added to the balance struct. Struct cleaned up. Transaction outcomes added as return types whick lets the caller know if a valid transaction was applied to a balance.


## Prompt 

I have updated the balances crates public functions, and cleaned both the balance and csv crate. lets implement deserialize_transaction to be able to parse transactions from its cells, complete the todo for the header check and row skip and complete the output serialisation of the the accounts in the the csv crate.  Lets also right some unit tests for the csv crate  and balances cate except for apply since I have added a todo to return a success response until implemented

## Response

Implemented the CSV input/output path and added unit tests.

Implemented
src/csv.rs

deserialize_transaction
Validates field count (3–4 fields; monetary rows need exactly 4).
Parses all five transaction types.
Parses client IDs as u16, distinguishing non-numeric from overflow.
Parses transaction IDs as u32.
Parses amounts into fixed-point 1/10,000ths without floating point, rejecting non-numeric, >4 decimals, negative, zero, and overflow.
Dispute/resolve/chargeback rows ignore their amount cell entirely.
stream_transactions
Skips the optional header only when it is the first row.
Skips blank lines.
Logs rejected rows and apply failures/ignored outcomes to the supplied log writer, then continues.
Returns ImportError::Read for fatal mid-stream I/O errors.
write_balances
Always writes the header.
Builds BalanceRow values from accounts.
Derives available = total - held.
Formats money canonically with trailing zeros trimmed (3, 1.5, 0.0001).
Preserves client ordering through BTreeMap.
Supporting changes

Added ImportError::Read to models.rs.
Added Display for balances::Reason so skip reasons log cleanly.
Tests
Added 40 unit tests in:

src/csv/tests.rs — parsing, field counts, IDs, amount scaling/precision/zero/negative/overflow, header detection, blank lines, skip logging, amount formatting, and balances output.
src/balances/tests.rs — empty state, account ordering, history separation, consumed IDs, and error/reason display. apply is not tested.
A test-only Balances::insert_account_for_test helper was added for output serialisation tests.

Verification
cargo fmt --all -- --check                              ✓
cargo clippy --all-targets --all-features -- -D warnings ✓
cargo test                                              ✓ 40 passed
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps          ✓
Smoke-tested the binary: header-only input prints just the header, and invalid rows log to stderr while stdout stays clean


## Prompt 

Look at the spec again and lets implement the apply in the balances crate according to the spec. Lets ensure to check for a tx_id being used before attempting the apply. Split it up to one function per transaction kind. Lets ensure we check for amount overflowing or becoming negative  as well as to check for available being sifficient for transactions ie total - held 

## Response

Implemented Balances::apply per the spec.

Changed
src/balances.rs
Duplicate tx_id check runs before any state change, only for deposits/withdrawals.
Locked accounts ignore every transaction kind.
One private method per kind: apply_deposit, apply_withdrawal, apply_dispute, apply_resolve, apply_chargeback.
Deposits create an account when absent and use checked_add.
Withdrawals require available = total − held >= amount.
Disputes require available funds before moving them into held, preserving total − held >= 0.
Resolve and chargeback use checked subtraction and reject negative held.
Chargeback of a withdrawal returns funds to total; chargeback of a deposit reduces total and held equally. The account is then locked and the history entry removed. The ID stays in the seen-set.
Added ApplyError::InvalidAmount for missing/non-positive monetary amounts, and derived PartialEq, Eq.
Removed the #[allow(dead_code)] on history, now used.
src/balances/tests.rs
Added apply coverage for every kind, duplicate replays, global ID uniqueness, locked accounts, unknown clients/transactions, wrong-client disputes, insufficient funds, held-fund protection, overflow, invalid amounts, dispute/resolve cycles, chargeback of both deposit and withdrawal, and permanent ID consumption.
Key behaviour
apply returns Ok(Outcome::Ignored(...)) for valid rows that cannot change state (duplicate, locked, insufficient funds, unknown tx), and Err(ApplyError) for invalid state transitions or arithmetic overflow. stream_transactions already logs both.

For a deposit chargeback I did not use available >= amount: it would incorrectly reject apply_chargeback_deposit_locks, where available is 1.0 and the charged-back amount is 2.5. A deposit chargeback reduces total and held by the same amount, so available is unchanged; the safe checks are that total and held do not go negative.

Verification
cargo fmt --all -- --check                              ✓
cargo clippy --all-targets --all-features -- -D warnings ✓
cargo test                                               ✓ 64 passed
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps           ✓
Every tests/data/*.input.csv fixture also matches its .expected.csv output.

No commit or push made.

## Prompt

In @tests/ lets write some integration tests to make use of the test data and verifies output ensure all casses pass against current out put


## Response

Added fixture-driven integration coverage.

New file
tests/fixtures.rs

Discovers every tests/data/*.input.csv and pairs it with the matching *.expected.csv.
Runs each input through the real pipeline:
Balances::new()
stream_transactions(...) with an in-memory log writer
write_balances(...) into an in-memory buffer
Compares the full balances CSV byte-for-byte with the expected fixture.
Collects every failure and reports all mismatches in one assertion, rather than stopping at the first.
Uses CARGO_MANIFEST_DIR, so it works regardless of the test runner’s working directory.
All 38 fixture pairs pass against the current implementation.

Verification
cargo fmt --all -- --check                              ✓
cargo clippy --all-targets --all-features -- -D warnings ✓
cargo test                                               ✓ 64 unit + 1 integration
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps           ✓
No commit or push made.


## Manual Corrections

The ApplyError struct seems to be redundant and is folded into the Reason struct. Dispute, Resolve and Chargeback tx ownership is updated to be checked before looking to apply transaction details. We ensure the same client who deposited/withdrew is the one who owns the other transaction. Inconistent overflow checking for parsting numbers were done which have been standardised to use checked functions.
