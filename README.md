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
- Transaction types and the header row are matched case-insensitively, so
  `DEPOSIT,1,1,1.0` is valid. The header is optional; if the first row lists all
  four column names in the wrong order the import fails with exit 1.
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
cargo test --test integration  # integration tests only
```

- Unit tests live next to the code in `src/*/tests.rs`.
- The single integration suite (`tests/integration.rs`) covers three layers:
  fixture replay of every `tests/data/*.input.csv` against its
  `*.expected.csv` **and** its `*.expected.log` skip reasons (every fixture
  pins its log, empty where nothing is rejected), edge-case tests asserting
  balances **and** skip logs for malformed or missed transactions, and CLI
  tests driving the real binary to verify exit codes and stdout/stderr
  separation.

## CI

`.github/workflows/ci.yml` builds the release binary, then runs the unit tests
and the integration suite (fixtures, edge cases, and CLI tests) on every push
to `master` and on pull requests.

## Documentation

| Document                                                     | Contents                                                                        |
| ------------------------------------------------------------ | ------------------------------------------------------------------------------- |
| [docs/spec.md](docs/spec.md)                                 | Authoritative functional spec: semantics, invariants, skip reasons, key flows   |
| [docs/design.md](docs/design.md)                             | High-level design and the transaction state machine                             |
| [docs/decisions.md](docs/decisions.md)                       | Key implementation decisions and their rationale                                |
| [docs/assumptions.md](docs/assumptions.md)                   | Assumptions taken where the original problem statement was ambiguous            |
| [docs/ai_usage/general.md](docs/ai_usage/general.md)         | How AI tools were used across the project and links to other AI usage           |

## Development

After cloning, install the shared git hook:

```sh
./.githooks/install.sh
```

The `pre-commit` hook runs `cargo fmt`, `cargo clippy`, and `cargo test` before
every commit. Bypass with `git commit --no-verify` when necessary.
