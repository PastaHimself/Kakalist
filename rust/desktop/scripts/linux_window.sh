#!/usr/bin/env bash
set -euo pipefail
exe=$(realpath "$1");test -x "$exe"
here=$(cd "$(dirname "$0")" && pwd)
root=$(mktemp -d);pulse=;capture=
cleanup() { if [[ -n "$capture" ]]; then kill "$capture" 2>/dev/null || :; wait "$capture" 2>/dev/null || :; fi; if [[ -n "$pulse" ]]; then kill "$pulse" 2>/dev/null || :;wait "$pulse" 2>/dev/null || :; fi; rm -rf -- "$root"; }
trap cleanup EXIT
mkdir -m 700 "$root"/{home,run,data,config,cache,tmp}
cat >"$root/pulse.pa" <<PULSE
load-module module-native-protocol-unix socket=$root/server auth-anonymous=1
load-module module-null-sink sink_name=kakalist_fixture rate=48000 channels=2
set-default-sink kakalist_fixture
PULSE
cat >"$root/asound.conf" <<'ALSA'
pcm.!default { type pulse }
ctl.!default { type pulse }
pcm.pulse { type pulse hint { show on description "pulse" } }
ctl.pulse { type pulse }
ALSA
HOME="$root/home" XDG_RUNTIME_DIR="$root/run" pulseaudio -n -F "$root/pulse.pa" --daemonize=no --use-pid-file=no --exit-idle-time=-1 --log-target="file:$root/pulse.log" &
pulse=$!
for _ in $(seq 1 60); do [[ -S "$root/server" ]] && PULSE_SERVER="unix:$root/server" pactl list short sinks | grep -q kakalist_fixture && break; sleep 0.1; done
if ! PULSE_SERVER="unix:$root/server" pactl list short sinks | grep -q kakalist_fixture; then
    tail -40 "$root/pulse.log" >&2; exit 1
fi
PULSE_SERVER="unix:$root/server" parec --device=kakalist_fixture.monitor --rate=48000 --channels=1 --format=s16le --latency-msec=30 --process-time-msec=10 --raw > "$root/capture.pcm" & capture=$!
args=("$here/linux_window.py" "$exe" "$root")
if [[ $# == 2 && $2 == --media ]]; then args=("$here/media_window.py" "$exe" "$root"); elif [[ $# == 2 && $2 == --remote ]]; then args=("$here/remote_window.py" "$exe" "$root"); elif [[ $# != 1 ]]; then [[ $# == 3 && $2 == --compat ]]; args=("$here/profile_rollback.py" "$exe" "$root" "$(realpath "$3")"); fi
env -u KAKALIST_LIBRARY_DIR HOME="$root/home" XDG_RUNTIME_DIR="$root/run" XDG_DATA_HOME="$root/data" XDG_CONFIG_HOME="$root/config" XDG_CACHE_HOME="$root/cache" PULSE_SERVER="unix:$root/server" ALSA_CONFIG_PATH="$root/asound.conf" LIBGL_ALWAYS_SOFTWARE=1 xvfb-run -a python3 "${args[@]}"
