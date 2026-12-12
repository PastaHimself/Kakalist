#!/bin/sh
# Host/JVM-only test; never install on a phone. Requires: built shared desktop jar, matching
# Kotlin compiler, Java and Rust toolchain, already cached dependencies (or explicit setup).
set -eu
: "${KOTLINC:=kotlinc}"
: "${JAVA:=java}"
: "${SHARED_DESKTOP_JAR:?Build :shared:desktopJar, then set SHARED_DESKTOP_JAR to its absolute path}"
repo=$(git rev-parse --show-toplevel)
cd "$repo"
test -f "$SHARED_DESKTOP_JAR"
cargo build --offline --locked --manifest-path rust/player/Cargo.toml -p kakalist-playlist-jni
target=${CARGO_TARGET_DIR:-"$repo/rust/player/target"}
case "$(uname -s)" in
  Linux) native="$target/debug/libkakalist_playlist_jni.so" ;;
  Darwin) native="$target/debug/libkakalist_playlist_jni.dylib" ;;
  *) echo 'Use a supported desktop JVM host.' >&2; exit 2 ;;
esac
test -f "$native"
out=$(mktemp -d)
trap 'rm -rf -- "$out"' EXIT HUP INT TERM
"$KOTLINC" -classpath "$SHARED_DESKTOP_JAR" "-Xfriend-paths=$SHARED_DESKTOP_JAR" \
  shared/src/jvmSharedMain/kotlin/com/metrolist/shared/recommendations/*.kt \
  rust/player/tests/jvm/RecommendWorkerSmoke.kt -include-runtime -d "$out/check.jar"
"$JAVA" -cp "$out/check.jar:$SHARED_DESKTOP_JAR" com.metrolist.shared.recommendations.RecommendWorkerSmokeKt "$native"
