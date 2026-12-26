# Runs the runnable Cargo test suites (root core + desktop when LIBTORCH
# is set) and aggregates the exit codes; the fork suite stays NOT RUN.
#
# The repo has two workspaces: the root one (crates/vha-core only) and
# apps/vha-desktop, which is its own workspace root because its
# Dioxus/GTK stack cannot share one lockfile with other native stacks
# (see the comments in Cargo.toml and apps/vha-desktop/Cargo.toml). A
# single `cargo test` at the root therefore misses the desktop app; this
# script runs both.
#
# apps/vha-desktop enables vha-core's `transcribe` feature, which needs
# libtorch at build time. Without $env:LIBTORCH the desktop tests are
# skipped with a clear message instead of failing obscurely.
#
# Suites this script deliberately does not run (listed explicitly so a
# green run never silently implies full coverage):
#   - fork (third_party/dioxus-desktop): its headless tests launch real
#     hidden windows (`check_app_exits`, a 60s deadman's switch, multi-
#     second sleeps) and need a display / WebView2; heavy and env-fragile,
#     so run manually if wanted:
#       cargo test --manifest-path third_party/dioxus-desktop/Cargo.toml
#
# Strict mode (-Strict, or $env:VHA_TEST_ALL_STRICT=1): a skipped suite
# that this script is expected to run (here: the desktop workspace when
# LIBTORCH is unset) fails the run (exit 1). The fork suite above stays
# listed as NOT RUN but does NOT fail strict mode: it is a vendored
# dependency's own interactive tests, not a repo suite that is expected
# to run here, so strict goes green when every runnable suite passes.
# The default (no switch) is unchanged: skips are reported, and the exit
# code reflects only the suites that ran.
#
# Usage: pwsh scripts/test-all.ps1 [-Strict]   (or run from any directory)

param(
    [switch]$Strict
)

$ErrorActionPreference = 'Stop'
$strict = $Strict.IsPresent -or $env:VHA_TEST_ALL_STRICT -eq '1'
$repo = Split-Path -Parent $PSScriptRoot
$failed = @()
$skipped = @()

Push-Location $repo
try {
    Write-Host '==> root workspace (crates/vha-core)' -ForegroundColor Cyan
    cargo test --workspace
    if ($LASTEXITCODE -ne 0) { $failed += 'root workspace' }

    Write-Host '==> desktop workspace (apps/vha-desktop)' -ForegroundColor Cyan
    if ([string]::IsNullOrWhiteSpace($env:LIBTORCH)) {
        Write-Host 'SKIP: LIBTORCH is not set. Set it to a libtorch distribution to run the desktop tests.' -ForegroundColor Yellow
        $skipped += 'desktop workspace (LIBTORCH unset)'
    } else {
        # Dev runs load the libtorch DLLs from $LIBTORCH\lib (see README).
        $env:PATH = "$env:LIBTORCH\lib;$env:PATH"
        cargo test --manifest-path apps/vha-desktop/Cargo.toml
        if ($LASTEXITCODE -ne 0) { $failed += 'desktop workspace' }
    }

    Write-Host '==> not covered by this script' -ForegroundColor Cyan
    Write-Host 'NOT RUN: fork workspace (third_party/dioxus-desktop) - headless window-launching tests (display/WebView2 dependent); run manually: cargo test --manifest-path third_party/dioxus-desktop/Cargo.toml' -ForegroundColor Yellow
    # Listed for honesty but NOT added to $skipped: the fork is excluded
    # from the strict-failure set (see header). Desktop LIBTORCH skip
    # above stays in $skipped, so strict still fails when it cannot run.
} finally {
    Pop-Location
}

if ($strict -and $skipped.Count -gt 0) {
    $failed += "not run (strict mode): $($skipped -join ', ')"
}
if ($failed.Count -gt 0) {
    Write-Host "FAILED: $($failed -join ', ')" -ForegroundColor Red
    exit 1
}
if ($skipped.Count -gt 0) {
    Write-Host "Not run: $($skipped -join ', ')" -ForegroundColor Yellow
}
Write-Host 'All runnable tests passed.' -ForegroundColor Green
exit 0
