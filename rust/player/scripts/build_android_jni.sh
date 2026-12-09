#!/usr/bin/env bash
# Builds exactly two library files, does not accept SDK licenses or touch a phone.
set -euo pipefail
: "${ANDROID_NDK_HOME:?Set ANDROID_NDK_HOME to the installed Android NDK}"
out=${1:?Usage: build_android_jni.sh NEW_OUTPUT_DIRECTORY}
[[ ! -e "$out" ]] || { echo "Refusing to overwrite existing output" >&2; exit 1; }
root=$(cd "$(dirname "$0")/.." && pwd)
: "${CARGO_TARGET_DIR:=$root/target}"
export CARGO_TARGET_DIR
case $(uname -s) in Linux) host=linux-x86_64;; Darwin) host=darwin-x86_64;; *) echo "Use a Linux or macOS NDK build host" >&2; exit 1;; esac
tools="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/$host/bin"
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
for entry in 'aarch64-linux-android arm64-v8a AARCH64_LINUX_ANDROID' 'x86_64-linux-android x86_64 X86_64_LINUX_ANDROID'; do
    read -r triple abi key <<<"$entry"
    linker="$tools/${triple}24-clang"
    test -x "$linker" || { echo "Missing NDK API 24 linker for $triple" >&2; exit 1; }
    env "CARGO_TARGET_${key}_LINKER=$linker" cargo build --manifest-path "$root/Cargo.toml" --locked --release -p kakalist-playlist-jni --target "$triple"
    mkdir -p "$tmp/$abi"
    cp "$CARGO_TARGET_DIR/$triple/release/libkakalist_playlist_jni.so" "$tmp/$abi/"
    symbols=$("$tools/llvm-readelf" --dyn-syms --wide "$tmp/$abi/libkakalist_playlist_jni.so")
    grep -F 'Java_com_metrolist_shared_playlistimport_RustPlaylistNative_parseV1' <<<"$symbols" >/dev/null
    grep -F 'Java_com_metrolist_shared_playback_RustQueueNative_planV1' <<<"$symbols" >/dev/null
done
mkdir -p "$(dirname "$out")"
mkdir "$out"
cp -R "$tmp/arm64-v8a" "$tmp/x86_64" "$out/"
