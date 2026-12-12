#!/usr/bin/env bash
# Fetch the ONNX Runtime 1.31.0 shared library for the face-recognition
# engine into src-tauri/resources/, where the platform Tauri configs
# (tauri.windows.conf.json / tauri.linux.conf.json / tauri.macos.conf.json)
# pick it up as a bundle resource. The app locates it at runtime through
# the Tauri resource dir (see face_infer::onnxruntime_dylib).
#
# Usage: bash src-tauri/fetch-ort.sh [windows|macos|linux]
# With no argument the platform is detected from uname. The downloaded
# binaries are git-ignored; release builds run this in CI
# (.github/workflows/tauri-release.yml).
set -euo pipefail

ORT_VERSION="1.31.0"
# Pinned SHA-256 of the official 1.31.0 release artifacts (computed
# from the microsoft/onnxruntime GitHub release). The downloaded
# library is executed in-process, so a mismatch aborts the fetch
# instead of bundling whatever bytes arrived. Update deliberately
# when ORT_VERSION changes.
ORT_SHA256_WIN="3958d8a44984160692c1b4ffd0de3cb48f8c39f9d34bb31e433db06e30b82195"
ORT_SHA256_LINUX="cc5c72baf5ae5c8238a6841f0897227be2d02826b9cf98eaf02fdefaeeb03a57"
ORT_SHA256_MACOS="1031b36dd3bdaa8d976a6130d9cf2a05e9be320b93ae804f8427b91dc3432afc"

verify_sha256() {
  file="$1"; expected="$2"
  if command -v sha256sum >/dev/null 2>&1; then
    echo "$expected  $file" | sha256sum -c - >/dev/null
  elif command -v shasum >/dev/null 2>&1; then
    echo "$expected  $file" | shasum -a 256 -c - >/dev/null
  else
    echo "cannot verify SHA-256 of $file (no sha256sum/shasum); refusing download" >&2
    exit 1
  fi
  echo "SHA-256 verified: $file"
}
BASE="https://github.com/microsoft/onnxruntime/releases/download/v${ORT_VERSION}"
cd "$(dirname "$0")"
mkdir -p resources
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

platform="${1:-}"
if [ -z "$platform" ]; then
  case "$(uname -s)" in
    Linux) platform=linux ;;
    Darwin) platform=macos ;;
    MINGW*|MSYS*|CYGWIN*) platform=windows ;;
    *) echo "cannot detect platform; pass windows|macos|linux" >&2; exit 1 ;;
  esac
fi

case "$platform" in
  windows)
    curl -fsSL -o "$TMP/ort.zip" "$BASE/onnxruntime-win-x64-${ORT_VERSION}.zip"
    verify_sha256 "$TMP/ort.zip" "$ORT_SHA256_WIN"
    unzip -o -q "$TMP/ort.zip" -d "$TMP/ort"
    cp "$TMP/ort/onnxruntime-win-x64-${ORT_VERSION}/lib/onnxruntime.dll" resources/
    cp "$TMP/ort/onnxruntime-win-x64-${ORT_VERSION}/lib/onnxruntime_providers_shared.dll" resources/
    # Note: this is the CPU package. DirectML/CUDA provider libraries are
    # distributed separately (NuGet / CUDA toolkit); placing a different
    # onnxruntime.dll build next to the app (or via ORT_DYLIB_PATH)
    # enables them - the provider ladder resolves what the library has.
    ;;
  macos)
    # Upstream ships only an arm64 package for 1.31.0; on Intel Macs the
    # library will not load and face features stay off (the app itself
    # is a universal binary and runs normally).
    curl -fsSL -o "$TMP/ort.tgz" "$BASE/onnxruntime-osx-arm64-${ORT_VERSION}.tgz"
    verify_sha256 "$TMP/ort.tgz" "$ORT_SHA256_MACOS"
    tar -xzf "$TMP/ort.tgz" -C "$TMP"
    cp -L "$TMP/onnxruntime-osx-arm64-${ORT_VERSION}/lib/libonnxruntime.${ORT_VERSION}.dylib" \
      resources/libonnxruntime.dylib
    ;;
  linux)
    curl -fsSL -o "$TMP/ort.tgz" "$BASE/onnxruntime-linux-x64-${ORT_VERSION}.tgz"
    verify_sha256 "$TMP/ort.tgz" "$ORT_SHA256_LINUX"
    tar -xzf "$TMP/ort.tgz" -C "$TMP"
    cp -L "$TMP/onnxruntime-linux-x64-${ORT_VERSION}/lib/libonnxruntime.so.${ORT_VERSION}" \
      resources/libonnxruntime.so
    ;;
  *)
    echo "unknown platform: $platform (expected windows|macos|linux)" >&2
    exit 1
    ;;
esac

echo "ONNX Runtime $ORT_VERSION ($platform) placed in src-tauri/resources/:"
ls -la resources/
