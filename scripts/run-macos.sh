#!/usr/bin/env bash
# Run the NKCleaner app on macOS.
# cargokit (the flutter_rust_bridge build step) needs rustup. Homebrew's rustup
# is keg-only, so it is put on PATH here instead of in your shell profile.
set -euo pipefail
if [ -d /opt/homebrew/opt/rustup/bin ]; then
  export PATH="/opt/homebrew/opt/rustup/bin:$PATH"
fi
cd "$(dirname "$0")/../app"
exec flutter run -d macos "$@"
