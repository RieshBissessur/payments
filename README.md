# Payments Transaction Processor

A CLI tool that processes transactions via CSV input and outputs user balances as CSV.

## Development

After cloning, install the shared git hook:

```sh
./.githooks/install.sh
```

The `pre-commit` hook runs `cargo fmt`, `cargo clippy`, and `cargo test` before every
commit. Bypass with `git commit --no-verify` when necessary.
