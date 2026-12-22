# Test, build and upload the Windows downloads to a draft GitHub release.
# The same steps as scripts/release.sh.
#
#   powershell -ExecutionPolicy Bypass -File scripts\release.ps1
#
# Run it on the same commit of main as on the other systems. The first run
# creates the draft and the others add their files to it. It never publishes:
# check the draft on GitHub and publish it there. Needs the GitHub CLI, signed
# in to an account that can write to the repo (gh auth login, or set GH_TOKEN).
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent

function Assert-Ok($what) {
    if ($LASTEXITCODE -ne 0) { throw "$what failed (exit code $LASTEXITCODE)" }
}

# This version's release as an object with Draft and Commit, or nothing.
function Find-Release {
    $lines = gh api 'repos/{owner}/{repo}/releases?per_page=100' --jq '.[] | [.tag_name, .draft, .target_commitish] | @tsv'
    Assert-Ok 'Reading the releases'
    foreach ($line in $lines) {
        $name, $draft, $target = $line -split "`t"
        if ($name -eq $tag) { return [pscustomobject]@{ Draft = $draft -eq 'true'; Commit = $target } }
    }
}

function Assert-Usable($release) {
    if (-not $release) { return }
    if (-not $release.Draft) { throw "$tag is already published. Raise the version in app\pubspec.yaml first." }
    if ($release.Commit -ne $commit) {
        throw "The $tag draft was started from another commit. Run 'git checkout $($release.Commit)', or delete the draft to start again."
    }
}

Push-Location $root
try {
    if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
        throw 'GitHub CLI (gh) not found. Install it: winget install GitHub.cli'
    }
    $canPush = gh api 'repos/{owner}/{repo}' --jq .permissions.push
    if ($canPush -ne 'true') {
        throw "This GitHub account cannot write to the repo. Run 'gh auth login' or set GH_TOKEN."
    }

    # Everyone must be able to see the code a download was built from.
    $changes = git status --porcelain
    Assert-Ok 'git status'
    if ($changes) { throw 'There are uncommitted changes. Commit or remove them first.' }
    git fetch --quiet origin main
    Assert-Ok 'git fetch'
    $commit = git rev-parse HEAD
    git merge-base --is-ancestor $commit FETCH_HEAD
    if ($LASTEXITCODE -ne 0) { throw "This commit is not on GitHub's main branch yet." }

    $line = Select-String -Path 'app\pubspec.yaml' -Pattern '^version:\s*([0-9.]+)'
    if (-not $line) { throw 'No version found in app\pubspec.yaml' }
    $version = $line.Matches[0].Groups[1].Value
    $tag = "v$version"
    Assert-Usable (Find-Release)

    & "$PSScriptRoot\ci.ps1" -Integration
    & "$PSScriptRoot\package-windows.ps1"

    # Look again: another machine may have created the draft in the meantime.
    $release = Find-Release
    Assert-Usable $release
    if (-not $release) {
        gh release create $tag --draft --prerelease --target $commit --title "NKCleaner $version" --notes-file packaging\release-notes.md
        Assert-Ok 'Creating the draft release'
    }
    gh release upload $tag "dist\NKCleaner-$version-windows-x64-setup.exe" "dist\NKCleaner-$version-windows-x64.zip" --clobber
    Assert-Ok 'Uploading the files'
    Write-Host "Uploaded to the $tag draft. Check and publish it on the repo's Releases page."
} finally {
    Pop-Location
}
