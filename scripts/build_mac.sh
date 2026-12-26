#!/bin/sh
# Release build on macOS: Blankey.app (PDFium in Contents/Frameworks) and a DMG, copied to dist/. With
# TAURI_SIGNING_PRIVATE_KEY set, also the signed Blankey_<arch>.app.tar.gz the updater installs
# (scripts/updater-manifest.sh).
#   scripts/build_mac.sh [aarch64|x86_64]    this Mac's architecture by default; the other one is cross-compiled
# Needs: rustup, cargo install tauri-cli --version "^2", cargo install cargo-about.
set -eu
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
HOST="$(uname -m | sed 's/arm64/aarch64/')"
case "${1:-}" in
    aarch64|x86_64) ARCH="$1"; shift ;;
    *) ARCH="$HOST" ;;
esac
TARGET="$ARCH-apple-darwin"
rustup target add "$TARGET"
[ -f src-tauri/pdfium/libpdfium.dylib ] || scripts/fetch-pdfium.sh
# the other architecture's PDFium is kept apart, so src-tauri/pdfium/ stays the one this Mac runs in development
PDFIUM=pdfium
if [ "$ARCH" != "$HOST" ]; then
    PDFIUM="target/pdfium-$ARCH"
    [ -f "src-tauri/$PDFIUM/libpdfium.dylib" ] || scripts/fetch-pdfium.sh "$ARCH" "src-tauri/$PDFIUM"
fi
scripts/fetch-ocr.sh
if [ -z "${BLANKEY_TELEMETRY_KEY:-}" ]; then
    echo "warning: BLANKEY_TELEMETRY_KEY is not set; this build sends anonymous statistics with the development key, which the official relay ignores" >&2
fi
if [ -z "${BLANKEY_MIXPANEL_TOKEN:-}" ]; then
    echo "warning: BLANKEY_MIXPANEL_TOKEN is not set; this build collects no beta usage data" >&2
fi
scripts/licenses.sh
scripts/stage-ui.sh
cd src-tauri
if [ -n "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then
    set -- --config '{"bundle":{"createUpdaterArtifacts":true}}' "$@"
fi
cargo tauri build --target "$TARGET" --config tauri.release.conf.json \
    --config "{\"bundle\":{\"macOS\":{\"frameworks\":[\"$PDFIUM/libpdfium.dylib\"]}}}" "$@"
BUNDLE="target/$TARGET/release/bundle"
mkdir -p "$ROOT/dist"
cp "$BUNDLE"/dmg/*.dmg "$ROOT/dist/"
if [ -n "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then
    cp "$BUNDLE/macos/Blankey.app.tar.gz" "$ROOT/dist/Blankey_$ARCH.app.tar.gz"
    cp "$BUNDLE/macos/Blankey.app.tar.gz.sig" "$ROOT/dist/Blankey_$ARCH.app.tar.gz.sig"
fi
cp THIRD_PARTY_LICENSES.html "$ROOT/dist/"
ls -lh "$ROOT/dist"
