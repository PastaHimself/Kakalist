#!/usr/bin/env bash
# Real JVM subprocess integration, independent of Android SDK/Compose dependencies.
set -euo pipefail
bin=$(realpath "${1:?usage: smoke_jvm.sh PATH_TO_KAKALIST}")
root=$(cd "$(dirname "$0")/../../.." && pwd)
cd "$root"
if [[ -n "${KOTLINC:-}" ]]; then
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  "$KOTLINC" shared/src/commonMain/kotlin/com/metrolist/shared/playlistimport/M3uRecords.kt \
    desktopApp/src/jvmMain/kotlin/com/metrolist/desktop/playlistimport/RustPlaylistClient.kt \
    rust/player/tests/jvm/BridgeSmoke.kt -include-runtime -d "$tmp/gate.jar"
  java -jar "$tmp/gate.jar" "$bin"
else
  # The repository wrapper validates the Gradle distribution checksum before unpacking it.
  ./gradlew --version >/dev/null
  version=$(sed -n 's|.*distributions/gradle-\([0-9.]*\)-bin.zip|\1|p' gradle/wrapper/gradle-wrapper.properties)
  base="${GRADLE_USER_HOME:-$HOME/.gradle}/wrapper/dists/gradle-$version-bin"
  gradle=$(find "$base" -maxdepth 2 -type d -name "gradle-$version" -print -quit)
  test -n "$gradle"
  stdlib=$(find "$gradle/lib" -maxdepth 1 -name 'kotlin-stdlib-[0-9]*.jar' -print -quit)
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  java -Xmx512m -cp "$gradle/lib/*:$gradle/lib/plugins/*" org.jetbrains.kotlin.cli.jvm.K2JVMCompiler -no-stdlib -no-reflect -classpath "$stdlib" -d "$tmp/gate.jar" \
    shared/src/commonMain/kotlin/com/metrolist/shared/playlistimport/M3uRecords.kt \
    desktopApp/src/jvmMain/kotlin/com/metrolist/desktop/playlistimport/RustPlaylistClient.kt \
    rust/player/tests/jvm/BridgeSmoke.kt
  java -cp "$tmp/gate.jar:$stdlib" com.metrolist.desktop.playlistimport.BridgeSmokeKt "$bin"
fi
