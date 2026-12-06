# Payments Transaction Processor

A CLI tool that processes payment transactions from a CSV file and prints the
resulting account balances as CSV. Deposits, withdrawals, disputes, resolves and
chargebacks are applied in-stream; rejected rows are logged to stderr with a reason.

## Usage

The tool reads one CSV of transactions and writes the balances CSV to `stdout`,
so the intended invocation is a plain redirect:

```sh
cargo run -- transactions.csv > accounts.csv
```

- `stdout` carries only the balances CSV, one row per client:
  `client,available,held,total,locked`.
- Rejected rows (with a skip reason) and fatal errors go to `stderr`, which the
  redirect leaves on the terminal; capture them with `2> rejects.log` if wanted.
- Skipped rows are not failures: the run still exits `0` and writes balances for
  everything that applied. Exit codes: `0` success, `1` processing failure, `2`
  bad usage.
- A release build behaves identically:
  `target/release/payments transactions.csv > accounts.csv`.

Example:

```console
$ cat transactions.csv
type,client,tx,amount
deposit,1,1,1.5
dispute,1,1
chargeback,1,1

$ cargo run -- transactions.csv > accounts.csv

$ cat accounts.csv
client,available,held,total,locked
1,0,0,0,true
```

The chargeback reversed the disputed deposit and locked the account, so the
balance is zero with `locked = true`.

With rejected rows, stdout and stderr stay separated:

```console
$ cargo run -- transactions.csv > accounts.csv 2> rejects.log
$ cat rejects.log
row 3: insufficient_funds
```

## Building and testing

```sh
cargo build --release   # binary at target/release/payments
cargo test              # unit tests + integration tests
cargo test --lib        # unit tests only
cargo test --test fixtures  # integration tests only
```

- Unit tests live next to the code in `src/*/tests.rs`.
- The integration test (`tests/fixtures.rs`) replays every fixture in
  `tests/data/*.input.csv` and compares the balances CSV against its
  `*.expected.csv`.

## CI

`.github/workflows/ci.yml` builds the release binary, then runs the unit tests
and the fixture-driven integration tests on every push to `master` and on pull
requests.

## Documentation

| Document                                                     | Contents                                                                        |
| ------------------------------------------------------------ | ------------------------------------------------------------------------------- |
| [docs/spec.md](docs/spec.md)                                 | Authoritative functional spec: semantics, invariants, skip reasons, key flows    |
| [docs/design.md](docs/design.md)                             | High-level design and the transaction state machine                              |
| [docs/decisions.md](docs/decisions.md)                       | Key implementation decisions and their rationale                                 |
| [docs/assumptions.md](docs/assumptions.md)                   | Assumptions taken where the original problem statement was ambiguous             |
| [docs/ai_usage/general.md](docs/ai_usage/general.md)         | How AI tools were used across the project                                        |
| [docs/ai_usage/spec_generation.md](docs/ai_usage/spec_generation.md)       | Generating the functional spec from the design and test cases       |
| [docs/ai_usage/test_generation.md](docs/ai_usage/test_generation.md)       | Generating input/output test cases and fixtures                     |
| [docs/ai_usage/spec_implementation.md](docs/ai_usage/spec_implementation.md) | Implementing the spec and the running implementation log           |

## Development

After cloning, install the shared git hook:

```sh
./.githooks/install.sh
```

The `pre-commit` hook runs `cargo fmt`, `cargo clippy`, and `cargo test` before
every commit. Bypass with `git commit --no-verify` when necessary.
