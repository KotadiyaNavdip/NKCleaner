#!/usr/bin/env bash
# Test, build and upload this system's download to a draft GitHub release.
# For macOS and Ubuntu; use release.ps1 on Windows.
#
#   scripts/release.sh
#
# Run it once on each system, on the same commit of main. The first run creates
# the draft and the others add their files to it. It never publishes: check the
# draft on GitHub and publish it there. Needs the GitHub CLI, signed in to an
# account that can write to the repo (gh auth login, or set GH_TOKEN).
set -euo pipefail

cd "$(dirname "$0")/.."
fail() { echo "$*" >&2; exit 1; }

command -v gh >/dev/null || fail "GitHub CLI (gh) not found. See https://cli.github.com"
[ "$(gh api 'repos/{owner}/{repo}' --jq .permissions.push)" = true ] ||
  fail "This GitHub account cannot write to the repo. Run 'gh auth login' or set GH_TOKEN."

# Everyone must be able to see the code a download was built from.
[ -z "$(git status --porcelain)" ] || fail "There are uncommitted changes. Commit or remove them first."
git fetch --quiet origin main
COMMIT="$(git rev-parse HEAD)"
git merge-base --is-ancestor "$COMMIT" FETCH_HEAD || fail "This commit is not on GitHub's main branch yet."

VERSION="$(sed -nE 's/^version:[[:space:]]*([0-9.]+).*/\1/p' app/pubspec.yaml)"
[ -n "$VERSION" ] || fail "No version found in app/pubspec.yaml"
TAG="v$VERSION"

# Prints "<is draft> <commit>" for this version's release, or nothing.
find_release() {
  gh api 'repos/{owner}/{repo}/releases?per_page=100' \
    --jq '.[] | [.tag_name, .draft, .target_commitish] | @tsv' |
    awk -v tag="$TAG" '$1 == tag { print $2, $3 }'
}
check_release() {
  case "$1" in
    "" | "true $COMMIT") ;;
    true*) fail "The $TAG draft was started from another commit. Run 'git checkout ${1#true }', or delete the draft to start again." ;;
    *) fail "$TAG is already published. Raise the version in app/pubspec.yaml first." ;;
  esac
}
release="$(find_release)"
check_release "$release"

scripts/ci.sh --integration

if [ "$(uname)" = Darwin ]; then
  scripts/package-macos.sh
  files=("dist/NKCleaner-$VERSION-macos.dmg")
else
  scripts/package-linux.sh
  files=("dist/nkcleaner_${VERSION}_$(dpkg --print-architecture).deb")
fi

# Look again: another machine may have created the draft in the meantime.
release="$(find_release)"
check_release "$release"
if [ -z "$release" ]; then
  gh release create "$TAG" --draft --prerelease --target "$COMMIT" \
    --title "NKCleaner $VERSION" --notes-file packaging/release-notes.md
fi
gh release upload "$TAG" "${files[@]}" --clobber
echo "Uploaded to the $TAG draft. Check and publish it on the repo's Releases page."
