#!/usr/bin/env bash
# Run the NKCleaner app on Ubuntu. Extra arguments go to `flutter run`.
set -euo pipefail
missing=()
for tool in flutter rustup clang cmake ninja pkg-config; do
  command -v "$tool" >/dev/null || missing+=("$tool")
done
if command -v pkg-config >/dev/null && ! pkg-config --exists gtk+-3.0; then
  missing+=("libgtk-3-dev")
fi
if command -v pkg-config >/dev/null && ! pkg-config --exists ayatana-appindicator3-0.1; then
  missing+=("libayatana-appindicator3-dev")
fi
if [ "${#missing[@]}" -gt 0 ]; then
  echo "Missing: ${missing[*]}. See 'App' in docs/development.md." >&2
  exit 1
fi
cd "$(dirname "$0")/../app"
exec flutter run -d linux "$@"
