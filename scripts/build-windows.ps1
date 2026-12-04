# Build the Rust/Tauri launcher for local Windows x64 testing.
[CmdletBinding()]
param(
    [switch]$BuildOnly
)

$ErrorActionPreference = 'Stop'

$projectRoot = Split-Path -Parent $PSScriptRoot
$frontendDir = Join-Path $projectRoot 'frontend'
$manifest = Join-Path $projectRoot 'rust-backend\Cargo.toml'
$targetDir = Join-Path $projectRoot 'rust-backend\target'
$target = 'x86_64-pc-windows-msvc'
$outputDir = Join-Path $projectRoot 'Release\win-x64-rust'
$appExe = Join-Path $outputDir 'XIVTheCalamity.exe'

if (-not (Get-Command node.exe -ErrorAction SilentlyContinue) -or
    -not (Get-Command npm.cmd -ErrorAction SilentlyContinue)) {
    throw 'Install Node.js 20 or later with npm and make sure both are on PATH.'
}
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw 'Install Rust and make sure Cargo is on PATH. Windows builds require the MSVC C++ Build Tools and Windows SDK.'
}

Push-Location -LiteralPath $projectRoot
try {
    Write-Host 'Installing locked frontend dependencies...'
    npm.cmd --prefix $frontendDir ci
    if ($LASTEXITCODE -ne 0) {
        throw "npm ci failed (exit code $LASTEXITCODE)."
    }

    Write-Host 'Building the Vite renderer...'
    npm.cmd --prefix $frontendDir run build:renderer
    if ($LASTEXITCODE -ne 0) {
        throw "Renderer build failed (exit code $LASTEXITCODE)."
    }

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
