# Run the NKCleaner app on Windows. Extra arguments go to `flutter run`.
#
#   powershell -ExecutionPolicy Bypass -File scripts\run-windows.ps1
$ErrorActionPreference = 'Stop'
foreach ($tool in 'flutter', 'rustup') {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
        throw "$tool is not on PATH. See 'App' in docs/development.md."
    }
}
Push-Location (Join-Path $PSScriptRoot '..\app')
try {
    flutter run -d windows @args
    exit $LASTEXITCODE
} finally {
    Pop-Location
}
