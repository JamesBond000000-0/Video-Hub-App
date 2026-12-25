<#
.SYNOPSIS
  Builds the release payload: vha-desktop.exe + ffmpeg/ffprobe sidecars +
  ONNX Runtime DLLs + libtorch DLLs assembled into
  apps/vha-desktop/dist/payload/.

.DESCRIPTION
  Runs `cargo build --release` via this package's manifest (the whole
  tree must be built in place — never copy apps/ alone), then copies the
  release exe and the sidecars core resolves beside the exe
  (<exe_dir>/ffmpeg.exe, <exe_dir>/ffprobe.exe, ORT DLLs) plus the
  libtorch DLLs from $env:LIBTORCH\lib into dist/payload/, printing each
  file's size and SHA256. Fails loudly (non-zero exit) if any input is
  missing, LIBTORCH included.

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

# Runtime DLLs for the speech-to-text engine. The desktop app builds
# vha-core with the `transcribe` feature, which links libtorch, so the
# release exe loads libtorch and its dependency DLLs at startup.
# LIBTORCH points at a libtorch distribution; its lib\ folder holds the
# DLLs. Missing LIBTORCH is a hard error here (before the long build),
# because the build itself cannot link without it.
#
# The DLLs are copied BESIDE the exe, not into a subfolder: on Windows
# the loader always searches the executable's own directory for the
# DLLs a process loads, so no PATH edit or add_dll_directory call is
# needed at startup. A subfolder would only add a startup registration
# step that must run before the ASR engine loads, for no benefit.
if (-not $env:LIBTORCH) {
    throw "LIBTORCH is not set. Point it at a libtorch distribution (e.g. `$env:LIBTORCH = 'C:\path\to\libtorch'); its lib\*.dll files are shipped beside the exe."
}
$libtorchLib = Join-Path $env:LIBTORCH 'lib'
if (-not (Test-Path -LiteralPath $libtorchLib -PathType Container)) {
    throw "LIBTORCH is set to '$env:LIBTORCH' but its lib folder does not exist: $libtorchLib"
}
$libtorchDlls = @(Get-ChildItem -LiteralPath $libtorchLib -Filter '*.dll' -File)
if ($libtorchDlls.Count -eq 0) {
    throw "No DLLs found in $libtorchLib; LIBTORCH does not look like a libtorch distribution."
}

# Sidecar source -> payload name. Core resolves ffmpeg/ffprobe beside the
# exe first (crates/vha-core/src/media.rs bundled_tool); ORT DLLs load
# from beside the exe as well. Sources are fetched by the sibling
# fetch-ffmpeg.sh / fetch-ort.sh scripts into packaging/sidecars/.
$sidecarDir = Join-Path $scriptDir 'sidecars'
$copies = @(
    @{ Source = (Join-Path $sidecarDir 'ffmpeg-x86_64-pc-windows-msvc.exe');  DestName = 'ffmpeg.exe' },
    @{ Source = (Join-Path $sidecarDir 'ffprobe-x86_64-pc-windows-msvc.exe'); DestName = 'ffprobe.exe' },
    @{ Source = (Join-Path $sidecarDir 'onnxruntime.dll');                   DestName = 'onnxruntime.dll' },
    @{ Source = (Join-Path $sidecarDir 'onnxruntime_providers_shared.dll');  DestName = 'onnxruntime_providers_shared.dll' }
)
# Append the libtorch DLLs. A libtorch build may bundle its own
# onnxruntime.dll (used only for ONNX export), which must not replace
# the ONNX Runtime the face engine loads; the face-engine copy wins and
# the libtorch one is skipped with a warning (libtorch inference does
# not need it).
$payloadNames = @($copies | ForEach-Object { $_.DestName })
foreach ($dll in $libtorchDlls) {
    if ($payloadNames -contains $dll.Name) {
        Write-Warning "Skipping libtorch DLL '$($dll.Name)': a payload file with that name already exists."
        continue
    }
    $copies += @{ Source = $dll.FullName; DestName = $dll.Name }
}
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
