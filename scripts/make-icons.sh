#!/usr/bin/env bash
# Regenerate the app icons from app/assets/icon/app_icon.svg.
#
#   scripts/make-icons.sh
#
# Needs Google Chrome (renders the SVG; ImageMagick's own SVG renderer gets
# gradients and filters wrong) and ImageMagick 7 (`magick`).
#
# macOS gets the full 1024 canvas, which keeps Apple's icon margin and shadow.
# Windows and Linux get the tile alone, cropped to its edges and without the shadow.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SVG="$ROOT/app/assets/icon/app_icon.svg"
MAC="$ROOT/app/macos/Runner/Assets.xcassets/AppIcon.appiconset"
ICO="$ROOT/app/windows/runner/resources/app_icon.ico"
LINUX="$ROOT/packaging/linux/icons"
CHROME="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

render() { # render <svg> <png>
  "$CHROME" --headless --disable-gpu --hide-scrollbars \
    --default-background-color=00000000 --window-size=1024,1024 \
    --user-data-dir="$TMP/chrome" --screenshot="$2" "file://$1" 2>/dev/null
}

# macOS: 1024 master, then every size the asset catalog lists.
render "$SVG" "$TMP/mac.png"
for size in 16 32 64 128 256 512 1024; do
  magick "$TMP/mac.png" -filter Lanczos -resize "${size}x${size}" \
    -strip "PNG32:$MAC/app_icon_${size}.png"
done

# Windows: crop the viewBox to the tile and drop the shadow filter.
sed -e 's/viewBox="0 0 1024 1024"/viewBox="100 100 824 824"/' \
    -e 's/ filter="url(#shadow)"//' "$SVG" >"$TMP/win.svg"
render "$TMP/win.svg" "$TMP/win.png"
magick "$TMP/win.png" -filter Lanczos \
  -define icon:auto-resize=256,128,64,48,32,24,16 "$ICO"

# Linux: the same tile, one PNG per size for the icon theme.
mkdir -p "$LINUX"
for size in 16 24 32 48 64 128 256 512; do
  magick "$TMP/win.png" -filter Lanczos -resize "${size}x${size}" \
    -strip "PNG32:$LINUX/$size.png"
done

echo "Icons written to $MAC, $ICO and $LINUX"
