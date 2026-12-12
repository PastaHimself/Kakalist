#!/bin/bash
set -euo pipefail
test "$(id -u)" != 0
test "$GITHUB_ACTIONS" = true
python3 -B -c 'import socket;assert {n for _,n in socket.if_nameindex()}=={"lo"}'
export ANDROID_USER_HOME="$RUNNER_TEMP/android-late"
export ANDROID_EMULATOR_HOME="$ANDROID_USER_HOME" ANDROID_AVD_HOME="$ANDROID_USER_HOME/avd"
mkdir -p "$ANDROID_AVD_HOME"
avd="$ANDROID_AVD_HOME/late.avd"
avdmanager create avd --name late --package "system-images;android-35;google_apis;x86_64" --path "$avd" --device pixel_2 </dev/null
test -s "$avd/config.ini"
printf 'avd.ini.encoding=UTF-8\npath=%s\ntarget=android-35\n' "$avd" >"$ANDROID_AVD_HOME/late.ini"
emulator -list-avds | grep -Fx late
adb start-server
export ANDROID_SERIAL=emulator-5554
emulator -avd late -port 5554 -no-window -no-audio -no-snapshot -gpu swiftshader_indirect \
    -no-boot-anim -memory 2048 -partition-size 2048 >"$RUNNER_TEMP/avd.log" 2>&1 &
pid=$!
cleanup() { adb emu kill >/dev/null 2>&1 || true; kill "$pid" 2>/dev/null || true; }
trap cleanup EXIT
for ((i=0;i<120;i++)); do
    kill -0 "$pid"
    if [[ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]]; then break; fi
    sleep 2
done
test "$(adb shell getprop sys.boot_completed | tr -d '\r')" = 1
test "$(adb shell getprop ro.build.version.sdk | tr -d '\r')" = 35
adb shell svc wifi disable
adb shell svc data disable
adb shell cmd connectivity airplane-mode enable
python3 -B scripts/phone_perf/offline.py
adb install -t androidApp/build/outputs/apk/debug/androidApp-debug.apk
adb install -t androidApp/build/outputs/apk/androidTest/debug/androidApp-debug-androidTest.apk
timeout -k 5 520 python3 -B scripts/home_late/control.py "$RUNNER_TEMP/late-proof/results"
