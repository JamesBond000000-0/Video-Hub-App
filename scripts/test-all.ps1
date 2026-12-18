# Runs every Cargo test in the repo and aggregates the exit codes.
#
# The repo has two workspaces: the root one (crates/vha-core + src-tauri)
# and apps/vha-desktop, which is its own workspace root because its
# Dioxus/GTK stack cannot share one lockfile with the Tauri stack (see
# the comments in Cargo.toml and apps/vha-desktop/Cargo.toml). A single
# `cargo test` at the root therefore misses the desktop app; this script
# runs both.
#
# apps/vha-desktop enables vha-core's `transcribe` feature, which needs
# libtorch at build time. Without $env:LIBTORCH the desktop tests are
# skipped with a clear message instead of failing obscurely.
#
# Usage: pwsh scripts/test-all.ps1   (or run from any directory)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$failed = @()

Push-Location $repo
try {
    Write-Host '==> root workspace (vha-core + src-tauri)' -ForegroundColor Cyan
    cargo test --workspace
    if ($LASTEXITCODE -ne 0) { $failed += 'root workspace' }

    Write-Host '==> desktop workspace (apps/vha-desktop)' -ForegroundColor Cyan
    if ([string]::IsNullOrWhiteSpace($env:LIBTORCH)) {
        Write-Host 'SKIP: LIBTORCH is not set. Set it to a libtorch distribution to run the desktop tests.' -ForegroundColor Yellow
    } else {
        # Dev runs load the libtorch DLLs from $LIBTORCH\lib (see README).
        $env:PATH = "$env:LIBTORCH\lib;$env:PATH"
        cargo test --manifest-path apps/vha-desktop/Cargo.toml
        if ($LASTEXITCODE -ne 0) { $failed += 'desktop workspace' }
    }
} finally {
    Pop-Location
}

if ($failed.Count -gt 0) {
    Write-Host "FAILED: $($failed -join ', ')" -ForegroundColor Red
    exit 1
}
Write-Host 'All runnable tests passed.' -ForegroundColor Green
exit 0
