#!/usr/bin/env bash
# Called only by the API35 disposable runner after its mandatory functional gates.
set -euo pipefail
A=$1; B=$2; common=$3; label=$4
[[ "$TARGET_API" == 35 && "$(adb shell getprop ro.kernel.qemu | tr -d '\r')" == 1 ]]
[[ "$(adb shell settings get global airplane_mode_on | tr -d '\r')" == 1 ]]
mkdir -p "$RUNNER_TEMP/ab-json"
for block in A1 B1 B2 A2; do
  app="$B"; [[ ${block:0:1} == B ]] || app="$A"
  adb install -r -t "$app" >/dev/null
  adb install -r -t "$common" >/dev/null
  [[ "$(adb shell pm clear com.metrolist.music.debug | tr -d '\r')" == Success ]]
  h=$(sha256sum "$app" | cut -d' ' -f1)
  t=$(sha256sum "$common" | cut -d' ' -f1)
  timeout -k 5 300 python3 scripts/benchmark_android_home.py --no-fling --disposable-emulator --serial "$ANDROID_SERIAL" \
    --package com.metrolist.music.debug --build-label "$label;block=$block;exact-installed-app=$h;same-test=$t" --runs 3 >"$RUNNER_TEMP/ab-json/$block.json"
  cat "$RUNNER_TEMP/ab-json/$block.json"
done
python3 scripts/home_ab/compare.py "$RUNNER_TEMP"/ab-json/{A1,B1,B2,A2}.json
