#!/usr/bin/env bash
# Fetch static ffmpeg/ffprobe builds into src-tauri/binaries/, named
# ffmpeg-<target-triple>[.exe] as Tauri's bundle.externalBin expects
# (the bundler strips the triple when placing them next to the app).
# Without these, packaged builds require ffmpeg on PATH.
#
# Usage: bash src-tauri/fetch-ffmpeg.sh [windows|macos|linux] [target-triple]
# With no arguments the platform (and an x86_64 triple) is detected.
# The downloaded binaries are git-ignored; see fetch-ort.sh.
set -euo pipefail

# Pinned upstream builds. The Windows and Linux URLs used to say
# "latest"/"release", so the bytes could change under the same URL; they
# now name one immutable release each and are verified against a
# SHA-256 before anything is unpacked (the binaries are executed by the
# app, so a mismatch aborts the fetch instead of bundling whatever
# arrived).
#
# To update a pin:
#   1. Windows: pick a dated release at
#      https://github.com/BtbN/FFmpeg-Builds/releases (tag
#      autobuild-YYYY-MM-DD-HH-MM), read the SHA-256 of the chosen
#      win64-gpl zip from that release's checksums.sha256 asset, and
#      update the tag, file name and hash together.
#   2. Linux: update FFMPEG_LINUX_VERSION and its SHA-256 (download the
#      file at the pinned URL once and hash it).
# Never point these back at a mutable "latest" URL.
FFMPEG_WINDOWS_TAG="autobuild-2026-12-17-12-44"
FFMPEG_WINDOWS_FILE="ffmpeg-N-130109-g56e11dfd4e-win64-gpl.zip"
FFMPEG_WINDOWS_SHA256="d2dc94a644b9f9fbaa443c6eae7672af47ed34c7dfd4d2ec5f1889d83c7a614b"
FFMPEG_LINUX_VERSION="7.0.2"
FFMPEG_LINUX_SHA256="abda8d77ce8309141f83ab8edf0596834087c52467f6badf376a6a2a4c87cf67"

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

cd "$(dirname "$0")"
mkdir -p binaries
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
    triple="${2:-x86_64-pc-windows-msvc}"
    curl -fL -o "$TMP/ffmpeg.zip" "https://github.com/BtbN/FFmpeg-Builds/releases/download/${FFMPEG_WINDOWS_TAG}/${FFMPEG_WINDOWS_FILE}"
    verify_sha256 "$TMP/ffmpeg.zip" "$FFMPEG_WINDOWS_SHA256"
    unzip -o -q "$TMP/ffmpeg.zip" -d "$TMP/ffmpeg"
    find "$TMP/ffmpeg" -name 'ffmpeg.exe' -exec cp {} "binaries/ffmpeg-${triple}.exe" \;
    find "$TMP/ffmpeg" -name 'ffprobe.exe' -exec cp {} "binaries/ffprobe-${triple}.exe" \;
    ;;
  linux)
    triple="${2:-x86_64-unknown-linux-gnu}"
    curl -fL -o "$TMP/ffmpeg.tar.xz" "https://johnvansickle.com/ffmpeg/releases/ffmpeg-${FFMPEG_LINUX_VERSION}-amd64-static.tar.xz"
    verify_sha256 "$TMP/ffmpeg.tar.xz" "$FFMPEG_LINUX_SHA256"
    tar -xJf "$TMP/ffmpeg.tar.xz" -C "$TMP/ffmpeg"
    find "$TMP/ffmpeg" -name 'ffmpeg' -type f -exec cp {} "binaries/ffmpeg-${triple}" \;
    find "$TMP/ffmpeg" -name 'ffprobe' -type f -exec cp {} "binaries/ffprobe-${triple}" \;
    ;;
  macos)
    # Native-arch triple by default; pass the triple explicitly for
    # the other slice of a universal build.
    if [ -z "${2:-}" ]; then
      case "$(uname -m)" in
        arm64) triple="aarch64-apple-darwin" ;;
        *) triple="x86_64-apple-darwin" ;;
      esac
    else
      triple="$2"
    fi
    native_triple=""
    case "$(uname -m)" in
      arm64) native_triple="aarch64-apple-darwin" ;;
      *) native_triple="x86_64-apple-darwin" ;;
    esac
    if [ "$triple" = "$native_triple" ] && command -v brew >/dev/null 2>&1; then
      brew install ffmpeg
      cp "$(brew --prefix ffmpeg)/bin/ffmpeg" "binaries/ffmpeg-${triple}"
      cp "$(brew --prefix ffmpeg)/bin/ffprobe" "binaries/ffprobe-${triple}"
    elif [ "$triple" = "x86_64-apple-darwin" ]; then
      # evermeet.cx still serves versioned Intel builds.
      curl -fL -o "$TMP/ffmpeg.zip" "https://evermeet.cx/ffmpeg/ffmpeg-9.1.zip"
      unzip -o -q "$TMP/ffmpeg.zip" -d "$TMP/ffmpeg"
      cp "$TMP/ffmpeg/ffmpeg" "binaries/ffmpeg-${triple}"
      curl -fL -o "$TMP/ffprobe.zip" "https://evermeet.cx/ffmpeg/ffprobe-9.1.zip"
      unzip -o -q "$TMP/ffprobe.zip" -d "$TMP/ffprobe"
      cp "$TMP/ffprobe/ffprobe" "binaries/ffprobe-${triple}"
    else
      echo "no static ffmpeg source for $triple on this machine; run on a matching-arch Mac with Homebrew" >&2
      exit 1
    fi
    ;;
  *)
    echo "unknown platform: $platform (expected windows|macos|linux)" >&2
    exit 1 ;;
esac

chmod +x "binaries/ffmpeg-${triple}"* "binaries/ffprobe-${triple}"* 2>/dev/null || true
echo "ffmpeg/ffprobe ($platform, $triple) placed in src-tauri/binaries/:"
ls -la binaries/
