#!/usr/bin/env bash
# From the fork root; no network or destructive steps. See README here for setup.
set -euo pipefail
export LC_ALL=C
: "${APP_CP:?set APP_CP to fork desktop runtime classpath}" "${COMPILER_CP:?set COMPILER_CP to Kotlin 2.5.0 compiler classpath}" "${SHARED_JAR:?set SHARED_JAR to pinned fork shared desktop jar}"
JAVA=${JAVA:-java}
out=${1:-benchmark-out}
mkdir -p "$out"; t=$(mktemp -d); trap 'rm -rf -- "$t"' EXIT
base=4d4df6beedfaaef8f2ce3409e75067096d0bf560
fork=2e156d87590538a3c1ed6a18d4f18f33ac1724ff
src=shared/src/commonMain/kotlin/com/metrolist/shared/viewmodels/HomeChipFeed.kt
for arm in Metrolist Kakalist; do
  rev=$base; [[ $arm == Kakalist ]] && rev=$fork
  mkdir "$t/$arm"; git show "$rev:$src" > "$t/$arm/HomeChipFeed.kt"
  "$JAVA" -Xmx600m -cp "$COMPILER_CP" org.jetbrains.kotlin.cli.jvm.K2JVMCompiler \
    -no-stdlib -no-reflect -jvm-target 17 "-Xfriend-paths=$SHARED_JAR" -classpath "$SHARED_JAR:$APP_CP:$COMPILER_CP" \
    "$t/$arm/HomeChipFeed.kt" benchmarks/home-pagination/Trial.kt -d "$t/$arm.jar"
done
printf 'arm,process,iteration,scenario,calls,nanoseconds,allocated_bytes,chip_reads,positive_decisions\n' > "$out/samples.csv"
for arm in Metrolist Kakalist Kakalist Metrolist Kakalist Metrolist Metrolist Kakalist; do
  n=$(($(wc -l < "$out/samples.csv")/18+1))
  "$JAVA" -Xms96m -Xmx192m -XX:ActiveProcessorCount=2 -cp "$t/$arm.jar:$SHARED_JAR:$APP_CP:$COMPILER_CP" TrialKt "$arm" "$n" >> "$out/samples.csv"
done
