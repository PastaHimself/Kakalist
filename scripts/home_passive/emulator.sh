#!/bin/bash
set -euo pipefail
test "$(id -u)" != 0
test "$GITHUB_ACTIONS" = true
test "$GITHUB_REPOSITORY" = PastaHimself/Kakalist
test "$GITHUB_HEAD_REF" = probe/home-passive-1c8951f
test "$GITHUB_EVENT_NAME" = pull_request
test "$GITHUB_BASE_REF" = perf/home-cold-publication
test "$HOME_PASSIVE_PROBE" = 1c8951f7a4b3cfa93bf876ea5f16bf21b77486e2
python3 -B -c 'import socket;assert {n for _,n in socket.if_nameindex()}=={"lo"}'
export ANDROID_USER_HOME="$RUNNER_TEMP/android-passive"
export ANDROID_EMULATOR_HOME="$ANDROID_USER_HOME" ANDROID_AVD_HOME="$ANDROID_USER_HOME/avd"
mkdir -p "$ANDROID_AVD_HOME"
avd="$ANDROID_AVD_HOME/passive.avd"
avdmanager create avd --name passive --package "system-images;android-35;google_apis;x86_64" --path "$avd" --device pixel_2 </dev/null
test -s "$avd/config.ini"
printf 'avd.ini.encoding=UTF-8\npath=%s\ntarget=android-35\n' "$avd" >"$ANDROID_AVD_HOME/passive.ini"
emulator -list-avds | grep -Fx passive
adb start-server
export ANDROID_SERIAL=emulator-5554
emulator -avd passive -port 5554 -no-window -no-audio -no-snapshot -gpu swiftshader_indirect \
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
test -z "$(adb shell pm list packages | tr -d '\r' | grep -Ex 'package:com.metrolist.music(\.benchmark|\.debug)?' || true)"
python3 -B scripts/phone_perf/offline.py
timeout -k 8 930 python3 -B scripts/home_passive/probe.py
