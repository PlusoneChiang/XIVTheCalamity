# Build the CPUI + Wry launcher for local Windows x64 testing.
[CmdletBinding()]
param(
    [switch]$BuildOnly
)

$ErrorActionPreference = 'Stop'

$projectRoot = Split-Path -Parent $PSScriptRoot
$manifest = Join-Path $projectRoot 'backend\Cargo.toml'
$targetDir = Join-Path $projectRoot 'backend\target'
$target = 'x86_64-pc-windows-msvc'
$outputDir = Join-Path $projectRoot 'Release\win-x64'
$appExe = Join-Path $outputDir 'XIVTheCalamity.exe'

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw 'Install Rust and make sure Cargo is on PATH. Windows builds require the MSVC C++ Build Tools and Windows SDK.'
}

Push-Location -LiteralPath $projectRoot
try {
    Write-Host 'Building the Rust desktop launcher for Windows x64...'
    cargo build --manifest-path $manifest --release --locked --target $target --target-dir $targetDir
    if ($LASTEXITCODE -ne 0) {
        throw "Cargo build failed (exit code $LASTEXITCODE). If the target is missing, run rustup target add $target."
    }

    $builtExe = Join-Path $targetDir "$target\release\xivthecalamity.exe"
    New-Item -ItemType Directory -Path $outputDir -Force | Out-Null
    Copy-Item -LiteralPath $builtExe -Destination $appExe -Force
    Write-Host "Build complete: $appExe"

    if (-not $BuildOnly -and (Read-Host 'Run the launcher now for testing? [y/N]') -match '^y$') {
        Start-Process -FilePath $appExe -WorkingDirectory $outputDir
    }
} finally {
    Pop-Location
}
