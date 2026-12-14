<#
.SYNOPSIS
  Builds the release payload: vha-desktop.exe + ffmpeg/ffprobe sidecars +
  ONNX Runtime DLLs assembled into apps/vha-desktop/dist/payload/.

.DESCRIPTION
  Runs `cargo build --release` via this package's manifest (the whole
  tree must be built in place — never copy apps/ alone), then copies the
  release exe and the sidecars core resolves beside the exe
  (<exe_dir>/ffmpeg.exe, <exe_dir>/ffprobe.exe, ORT DLLs) into
  dist/payload/, printing each file's size and SHA256. Fails loudly
  (non-zero exit) if any input is missing.

  No `portable` marker is written: dist/payload/ is the shared base for
  both the NSIS installer and the portable zip; the zip step adds the
  marker (see docs/superpowers/specs/2026-12-14-phase4-distribution-design.md).
#>
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'

# apps/vha-desktop/packaging/build-payload.ps1 -> repo root is 3 levels up.
$scriptDir = $PSScriptRoot
$desktopDir = Split-Path -Parent $scriptDir
$appsDir = Split-Path -Parent $desktopDir
$repoRoot = Split-Path -Parent $appsDir

$manifestPath = Join-Path $desktopDir 'Cargo.toml'
$payloadDir = Join-Path $desktopDir 'dist\payload'

# Sidecar source -> payload name. Core resolves ffmpeg/ffprobe beside the
# exe first (crates/vha-core/src/media.rs bundled_tool); ORT DLLs load
# from beside the exe as well.
$copies = @(
    @{ Source = (Join-Path $repoRoot 'src-tauri\binaries\ffmpeg-x86_64-pc-windows-msvc.exe');  DestName = 'ffmpeg.exe' },
    @{ Source = (Join-Path $repoRoot 'src-tauri\binaries\ffprobe-x86_64-pc-windows-msvc.exe'); DestName = 'ffprobe.exe' },
    @{ Source = (Join-Path $repoRoot 'src-tauri\resources\onnxruntime.dll');                   DestName = 'onnxruntime.dll' },
    @{ Source = (Join-Path $repoRoot 'src-tauri\resources\onnxruntime_providers_shared.dll');  DestName = 'onnxruntime_providers_shared.dll' }
)
$exeSource = Join-Path $desktopDir 'target\release\vha-desktop.exe'
$copies = @(@{ Source = $exeSource; DestName = 'vha-desktop.exe' }) + $copies

# Fail loudly on missing sidecar inputs before spending time building.
$missing = @($copies | Where-Object { $_.DestName -ne 'vha-desktop.exe' -and -not (Test-Path -LiteralPath $_.Source -PathType Leaf) })
if ($missing.Count -gt 0) {
    foreach ($entry in $missing) {
        Write-Host "MISSING INPUT: $($entry.Source)" -ForegroundColor Red
    }
    throw "Payload assembly aborted: $($missing.Count) sidecar input(s) missing (see above)."
}

Write-Host "Building release binary (manifest: $manifestPath) ..."
& cargo build --release --manifest-path $manifestPath
if ($LASTEXITCODE -ne 0) {
    throw "cargo build --release failed with exit code $LASTEXITCODE."
}

if (-not (Test-Path -LiteralPath $exeSource -PathType Leaf)) {
    throw "Release exe not found after build: $exeSource"
}

# Recreate the payload folder so stale files never linger.
if (Test-Path -LiteralPath $payloadDir) {
    Remove-Item -LiteralPath $payloadDir -Recurse -Force
}
New-Item -ItemType Directory -Path $payloadDir -Force | Out-Null

foreach ($entry in $copies) {
    if (-not (Test-Path -LiteralPath $entry.Source -PathType Leaf)) {
        throw "Missing payload input: $($entry.Source)"
    }
    Copy-Item -LiteralPath $entry.Source -Destination (Join-Path $payloadDir $entry.DestName) -Force
}

Write-Host ""
Write-Host "Payload assembled in $payloadDir :"
$total = 0L
foreach ($entry in $copies) {
    $dest = Join-Path $payloadDir $entry.DestName
    if (-not (Test-Path -LiteralPath $dest -PathType Leaf)) {
        throw "Payload file missing after copy: $dest"
    }
    $item = Get-Item -LiteralPath $dest
    $hash = (Get-FileHash -LiteralPath $dest -Algorithm SHA256).Hash
    $total += $item.Length
    $sizeMiB = [math]::Round($item.Length / 1MB, 2)
    Write-Host ("  {0,-38} {1,12} bytes ({2,8} MiB)  SHA256 {3}" -f $entry.DestName, $item.Length, $sizeMiB, $hash)
}
Write-Host ("  {0,-38} {1,12} bytes ({2,8} MiB)" -f 'TOTAL', $total, [math]::Round($total / 1MB, 2))
