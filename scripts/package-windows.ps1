# Build the Windows release: a portable zip and an installer, in dist\.
#
#   powershell -ExecutionPolicy Bypass -File scripts\package-windows.ps1
#   powershell -ExecutionPolicy Bypass -File scripts\package-windows.ps1 -SkipInstaller
#
# The installer needs Inno Setup 6.3 or later (winget install JRSoftware.InnoSetup).
# Neither file is code-signed, so SmartScreen warns when they are first opened.
param([switch]$SkipInstaller)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$dist = Join-Path $root 'dist'
$release = Join-Path $root 'app\build\windows\x64\runner\Release'

$line = Select-String -Path (Join-Path $root 'app\pubspec.yaml') -Pattern '^version:\s*([0-9.]+)'
if (-not $line) { throw 'No version found in app\pubspec.yaml' }
$version = $line.Matches[0].Groups[1].Value

# Find Inno Setup first, so a missing tool does not waste a build.
$iscc = $null
if (-not $SkipInstaller) {
    $command = Get-Command iscc -ErrorAction SilentlyContinue
    $places = @(
        $(if ($command) { $command.Source }),
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    )
    $iscc = $places | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
    if (-not $iscc) {
        throw 'Inno Setup 6 not found. Install it (winget install JRSoftware.InnoSetup) or pass -SkipInstaller.'
    }
}

Push-Location (Join-Path $root 'app')
try {
    flutter build windows --release
    if ($LASTEXITCODE -ne 0) { throw 'flutter build failed' }
} finally {
    Pop-Location
}

# Ship the Visual C++ runtime next to the app, so it also starts on a PC that
# does not have the redistributable installed.
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
if (-not (Test-Path $vswhere)) { throw 'Visual Studio not found (vswhere.exe is missing)' }
$vs = & $vswhere -latest -products * -property installationPath
$crt = Get-ChildItem "$vs\VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT" -Directory |
    Where-Object { Test-Path (Join-Path $_.FullName 'vcruntime140_1.dll') } |
    Sort-Object FullName | Select-Object -Last 1
if (-not $crt) { throw "Visual C++ runtime not found under $vs\VC\Redist" }
foreach ($dll in 'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') {
    Copy-Item (Join-Path $crt.FullName $dll) $release -Force
}

New-Item -ItemType Directory -Force $dist | Out-Null
$zip = Join-Path $dist "NKCleaner-$version-windows-x64.zip"
Compress-Archive -Path (Join-Path $release '*') -DestinationPath $zip -Force
Write-Host "Wrote $zip"

if ($iscc) {
    & $iscc /Qp "/DAppVersion=$version" "/DSourceDir=$release" "/DOutputDir=$dist" (Join-Path $root 'packaging\windows\nkcleaner.iss')
    if ($LASTEXITCODE -ne 0) { throw 'Inno Setup failed' }
    Write-Host "Wrote $(Join-Path $dist "NKCleaner-$version-windows-x64-setup.exe")"
}
