#!/usr/bin/env bash
# Local CI for NKCleaner. GitHub Actions is disabled; run this before pushing.
#
#   scripts/ci.sh                 engine + app checks (~1 min)
#   scripts/ci.sh --integration   also run the macOS integration tests
set -euo pipefail

INTEGRATION=0
[ "${1:-}" = "--integration" ] && INTEGRATION=1

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
step() { printf '\n\033[1m==> %s\033[0m\n' "$*"; }

step "engine: format"
(cd "$ROOT/engine" && cargo fmt --check)

step "engine: clippy"
(cd "$ROOT/engine" && cargo clippy --all-targets --quiet -- -D warnings)

step "engine: tests"
(cd "$ROOT/engine" && cargo test --quiet)

# cargokit (app build) needs rustup; Homebrew's rustup is keg-only, so add it
# only now, after the engine checks ran with your default cargo.
if [ -d /opt/homebrew/opt/rustup/bin ]; then
  export PATH="/opt/homebrew/opt/rustup/bin:$PATH"
fi

# Catch Windows-only compile errors here. Needs, once:
#   rustup target add x86_64-pc-windows-msvc && rustup component add clippy
WIN=x86_64-pc-windows-msvc
if command -v rustup >/dev/null &&
  rustup target list --installed | grep -qx "$WIN" &&
  rustup component list --installed | grep -q '^clippy'; then
  step "engine: clippy for Windows"
  (cd "$ROOT/engine" && cargo clippy --all-targets --quiet --target "$WIN" \
    --target-dir target/windows-check -- -D warnings)
else
  step "engine: clippy for Windows (skipped: rustup target $WIN or clippy missing)"
fi

step "app: format"
(cd "$ROOT/app" && dart format --output=none --set-exit-if-changed lib test integration_test)

step "app: analyze"
(cd "$ROOT/app" && flutter analyze)

step "app: tests"
(cd "$ROOT/app" && flutter test)

if [ "$INTEGRATION" = 1 ]; then
  step "app: macOS integration tests"
  (cd "$ROOT/app" && flutter test integration_test -d macos)
fi

printf '\n\033[1;32mAll checks passed.\033[0m\n'
