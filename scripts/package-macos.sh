#!/usr/bin/env bash
# Build the macOS download: dist/NKCleaner-<version>-macos.dmg
#
#   scripts/package-macos.sh
#
# The app runs on Apple silicon and Intel Macs with macOS 12 or later. It is
# not notarized (that needs a paid Apple Developer ID), so macOS blocks it the
# first time it is opened. See 'Download' in README.md.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
# cargokit needs rustup; Homebrew's is keg-only.
if [ -d /opt/homebrew/opt/rustup/bin ]; then
  export PATH="/opt/homebrew/opt/rustup/bin:$PATH"
fi

VERSION="$(sed -nE 's/^version:[[:space:]]*([0-9.]+).*/\1/p' "$ROOT/app/pubspec.yaml")"
[ -n "$VERSION" ] || { echo "No version found in app/pubspec.yaml" >&2; exit 1; }

(cd "$ROOT/app" && flutter build macos --release)

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
APP="$TMP/dmg/NKCleaner.app"
mkdir "$TMP/dmg"
ditto "$ROOT/app/build/macos/Build/Products/Release/NKCleaner.app" "$APP"
ln -s /Applications "$TMP/dmg/Applications"

# Xcode adds a debugging permission (get-task-allow) when it signs without a
# certificate. Sign again with only the app's own permissions.
codesign --force --sign - --entitlements "$ROOT/app/macos/Runner/Release.entitlements" "$APP"
codesign --verify --deep --strict "$APP"
case "$(codesign -d --entitlements - "$APP" 2>/dev/null)" in
  *get-task-allow*)
    echo "The app still has the get-task-allow debugging permission" >&2
    exit 1
    ;;
esac
for arch in arm64 x86_64; do
  lipo "$APP/Contents/MacOS/NKCleaner" -verify_arch "$arch" || {
    echo "The app was not built for $arch" >&2
    exit 1
  }
done

mkdir -p "$ROOT/dist"
DMG="$ROOT/dist/NKCleaner-$VERSION-macos.dmg"
hdiutil create -quiet -ov -format UDZO -volname NKCleaner -srcfolder "$TMP/dmg" "$DMG"
echo "Wrote $DMG"
