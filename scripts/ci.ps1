# Local CI for NKCleaner on Windows. The same checks as scripts/ci.sh.
#
#   powershell -ExecutionPolicy Bypass -File scripts\ci.ps1
#   powershell -ExecutionPolicy Bypass -File scripts\ci.ps1 -Integration
param([switch]$Integration)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent

function Step($name, $dir, [scriptblock]$command) {
    Write-Host "`n==> $name" -ForegroundColor Cyan
    Push-Location (Join-Path $root $dir)
    try {
        $global:LASTEXITCODE = 0
        & $command
        if ($LASTEXITCODE -ne 0) { throw "$name failed (exit code $LASTEXITCODE)" }
    } finally {
        Pop-Location
    }
}

Step 'engine: format' 'engine' { cargo fmt --check }
Step 'engine: clippy' 'engine' { cargo clippy --all-targets --quiet '--' -D warnings }
Step 'engine: tests' 'engine' { cargo test --quiet }
Step 'app: Rust bridge tests' 'app\rust' { cargo test --quiet }
Step 'app: format' 'app' { dart format --output=none --set-exit-if-changed lib test integration_test }
Step 'app: analyze' 'app' { flutter analyze }
Step 'app: tests' 'app' { flutter test }
if ($Integration) {
    Step 'app: Windows integration tests' 'app' { flutter test integration_test -d windows }
}
Write-Host "`nAll checks passed." -ForegroundColor Green
