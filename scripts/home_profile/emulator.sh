#!/bin/bash
set -euo pipefail
test "$(id -u)" != 0
test "$GITHUB_ACTIONS" = true
test "$GITHUB_REPOSITORY" = PastaHimself/Kakalist
test "$GITHUB_HEAD_REF" = probe/home-profile-e157216
test "$GITHUB_EVENT_NAME" = pull_request
test "$GITHUB_BASE_REF" = main
test "$HOME_PROFILE_PROBE" = e15721635bbbb48e6d8a616547398d8f01238a8a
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
# Fresh AVD setup can override an earlier Wi-Fi toggle: 2 means ON in airplane mode.
mode() { timeout 4 adb shell "$@" | tr -d '\r'; }
mode svc data disable
mode cmd connectivity airplane-mode enable
stable=0
end=$((SECONDS + 25))
for ((i=0;i<20 && SECONDS<end;i++)); do
    if [[ "$(mode am get-started-user-state 0)" == RUNNING_UNLOCKED &&
          "$(mode cmd connectivity airplane-mode)" == enabled ]]; then
        case "$(mode settings get global wifi_on)" in
            0|3) stable=$((stable+1)); if (( stable == 3 )); then break; fi ;;
            1|2) stable=0; mode svc wifi disable ;;
            *) stable=0 ;;
        esac
    else
        stable=0
    fi
    sleep 1
done
test "$stable" = 3
test -z "$(adb shell pm list packages | tr -d '\r' | grep -Ex 'package:com.metrolist.music(\.benchmark|\.debug)?' || true)"
python3 -B scripts/phone_perf/offline.py
timeout -k 8 930 python3 -B scripts/home_profile/probe.py
