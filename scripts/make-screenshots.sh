#!/usr/bin/env bash
# Take the screenshots in docs/images again, on macOS. Run it after a design
# change. The pictures show sample data only; see app/integration_test/screenshots.dart.
#
#   scripts/make-screenshots.sh
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
# cargokit needs rustup; Homebrew's is keg-only.
if [ -d /opt/homebrew/opt/rustup/bin ]; then
  export PATH="/opt/homebrew/opt/rustup/bin:$PATH"
fi
mkdir -p "$ROOT/docs/images"
cd "$ROOT/app"
flutter test integration_test/screenshots.dart -d macos --dart-define=OUT_DIR="$ROOT/docs/images"
ls -lh "$ROOT/docs/images"
