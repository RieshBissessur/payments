#!/usr/bin/env sh
# Install this repo's shared git hooks.
# Usage: ./.githooks/install.sh   (run once, after cloning)
set -e

root="$(git rev-parse --show-toplevel)"
git -C "$root" config core.hooksPath .githooks

echo "Git hooks installed: pre-commit now runs cargo fmt, clippy, and tests."
