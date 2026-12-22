#!/usr/bin/env bash
# Local CI for NKCleaner on macOS and Ubuntu (ci.ps1 on Windows). GitHub Actions is disabled; run this before pushing.
#
#   scripts/ci.sh                 engine + app checks (~1 min)
#   scripts/ci.sh --integration   also run the app's integration tests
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

# Catch compile errors that only happen on the other systems. Needs, once:
#   rustup target add x86_64-pc-windows-msvc x86_64-unknown-linux-gnu
#   rustup component add clippy
lint_for() { # lint_for <name> <rustup target>
  if command -v rustup >/dev/null &&
    rustup target list --installed | grep -qx "$2" &&
    rustup component list --installed | grep -q '^clippy'; then
    step "engine: clippy for $1"
    (cd "$ROOT/engine" && cargo clippy --all-targets --quiet --target "$2" \
      --target-dir target/cross-check -- -D warnings)
  else
    step "engine: clippy for $1 (skipped: rustup target $2 or clippy missing)"
  fi
}
lint_for Windows x86_64-pc-windows-msvc
[ "$(uname)" = Linux ] || lint_for Linux x86_64-unknown-linux-gnu

step "app: Rust bridge tests"
(cd "$ROOT/app/rust" && cargo test --quiet)

step "app: format"
(cd "$ROOT/app" && dart format --output=none --set-exit-if-changed lib test integration_test)

step "app: analyze"
(cd "$ROOT/app" && flutter analyze)

step "app: tests"
(cd "$ROOT/app" && flutter test)

if [ "$INTEGRATION" = 1 ]; then
  run=()
  if [ "$(uname)" = Linux ]; then
    device=linux
    # Without a desktop session, use a virtual screen.
    [ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ] || run=(xvfb-run -a)
  else
    device=macos
  fi
  step "app: $device integration tests"
  (cd "$ROOT/app" && ${run[@]+"${run[@]}"} flutter test integration_test -d "$device")
fi

printf '\n\033[1;32mAll checks passed.\033[0m\n'
