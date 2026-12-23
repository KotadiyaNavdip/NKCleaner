#!/usr/bin/env bash
# Build the Ubuntu package: dist/nkcleaner_<version>_<arch>.deb
#
#   scripts/package-linux.sh
#   sudo apt install ./dist/nkcleaner_*.deb
#
# The package runs on the Ubuntu release it was built on and newer ones, and
# only on this machine's processor type. Build on 22.04 to cover all supported
# releases. Needs dpkg-dev as well as what the app needs to build.
set -euo pipefail
umask 022

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ID=com.nkcleaner.nkcleaner
for tool in flutter dpkg-deb dpkg-shlibdeps; do
  command -v "$tool" >/dev/null || {
    echo "$tool not found. See 'App' in docs/development.md." >&2
    exit 1
  }
done

VERSION="$(sed -nE 's/^version:[[:space:]]*([0-9.]+).*/\1/p' "$ROOT/app/pubspec.yaml")"
[ -n "$VERSION" ] || { echo "No version found in app/pubspec.yaml" >&2; exit 1; }
ARCH="$(dpkg --print-architecture)"
case "$ARCH" in
  amd64) BUNDLE="$ROOT/app/build/linux/x64/release/bundle" ;;
  arm64) BUNDLE="$ROOT/app/build/linux/arm64/release/bundle" ;;
  *) echo "Unsupported processor type: $ARCH" >&2; exit 1 ;;
esac

(cd "$ROOT/app" && flutter build linux --release)

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
PKG="$TMP/pkg"
APP="$PKG/usr/lib/nkcleaner"
mkdir -p "$APP" "$PKG/usr/bin" "$PKG/usr/share/applications" "$PKG/DEBIAN"
cp -R "$BUNDLE/." "$APP/"
# The app finds its files next to the real program, so a link is enough.
ln -s ../lib/nkcleaner/nkcleaner "$PKG/usr/bin/nkcleaner"
install -m 644 "$ROOT/packaging/linux/$ID.desktop" "$PKG/usr/share/applications/"
for png in "$ROOT"/packaging/linux/icons/*.png; do
  size="$(basename "$png" .png)"
  install -D -m 644 "$png" "$PKG/usr/share/icons/hicolor/${size}x${size}/apps/$ID.png"
done
find "$APP" -type d -exec chmod 755 {} +
find "$APP" -type f -exec chmod 644 {} +
chmod 755 "$APP/nkcleaner"

# Work out which system packages the program and its libraries need.
# libapp.so is the compiled Dart code and links to nothing.
mkdir -p "$TMP/debian"
printf 'Source: nkcleaner\n\nPackage: nkcleaner\nArchitecture: any\n' >"$TMP/debian/control"
libs=()
for so in "$APP"/lib/*.so; do
  [ "$(basename "$so")" = libapp.so ] || libs+=("$so")
done
DEPENDS="$(cd "$TMP" && dpkg-shlibdeps -O --ignore-missing-info -l"$APP/lib" \
  "$APP/nkcleaner" "${libs[@]}" | sed -n 's/^shlibs:Depends=//p')"
[ -n "$DEPENDS" ] || { echo "Could not work out the package's dependencies" >&2; exit 1; }

cat >"$PKG/DEBIAN/control" <<CONTROL
Package: nkcleaner
Version: $VERSION
Architecture: $ARCH
Maintainer: NKCleaner <KotadiyaNavdip@users.noreply.github.com>
Installed-Size: $(du -sk "$PKG/usr" | cut -f1)
Depends: $DEPENDS
Recommends: git, xdg-utils
Section: utils
Priority: optional
Homepage: https://github.com/KotadiyaNavdip/NKCleaner
Description: Developer cleanup and storage tool
 Finds development projects with their build output, developer caches and the
 disk space AI tools use, and shows how much can be freed before anything is
 removed.
CONTROL

mkdir -p "$ROOT/dist"
DEB="$ROOT/dist/nkcleaner_${VERSION}_${ARCH}.deb"
dpkg-deb --build --root-owner-group "$PKG" "$DEB"
echo "Wrote $DEB"
