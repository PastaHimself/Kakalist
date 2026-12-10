#!/usr/bin/env bash
# Build static archives separately for physical ARM64 and simulator ARM64. No signing or device access.
set -euo pipefail
[[ "$(uname -s)" == Darwin ]] || { echo "Apple SDKs and xcrun on macOS required" >&2; exit 1; }
out=${1:?pass a new output directory}
[[ ! -e "$out" ]] || { echo "Output already exists" >&2; exit 1; }
root=$(cd "$(dirname "$0")/.." && pwd)
: "${CARGO_TARGET_DIR:=$root/target}"; export CARGO_TARGET_DIR
# Standard Apple SDK linker; no developer or App Store credentials.
for entry in 'aarch64-apple-ios iphoneos iosArm64' 'aarch64-apple-ios-sim iphonesimulator iosSimulatorArm64';do
    read -r triple sdk sub <<<"$entry"
    SDKROOT="$(xcrun --sdk "$sdk" --show-sdk-path)" cargo rustc --locked --release --manifest-path "$root/Cargo.toml" -p kakalist-playlist-c --target "$triple" --crate-type staticlib
done
mkdir -p "$out/iosArm64" "$out/iosSimulatorArm64"
cp "$CARGO_TARGET_DIR/aarch64-apple-ios/release/libkakalist_playlist_c.a" "$out/iosArm64/"
cp "$CARGO_TARGET_DIR/aarch64-apple-ios-sim/release/libkakalist_playlist_c.a" "$out/iosSimulatorArm64/"
