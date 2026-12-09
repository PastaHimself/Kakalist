#!/usr/bin/env bash
# Start the original playback state and Java Sound pipeline with only a synthetic, private null sink.
set -euo pipefail
: "${KAKALIST_TEST_CLASSPATH:?existing JVM test classpath file}" "${KAKALIST_TEST_DECK_BIN:?built local deck binary}" "${JAVA_HOME:?non-headless full JDK 25}"
test -s "$KAKALIST_TEST_CLASSPATH";test -x "$KAKALIST_TEST_DECK_BIN";test -f "$JAVA_HOME/lib/libawt_xawt.so"
mode=${1:-backend};case "$mode" in backend|--full-app) ;; *) exit 2;; esac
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
python3 - "$KAKALIST_TEST_CLASSPATH" "$root/java.args" <<'PY'
import pathlib,sys
s=pathlib.Path(sys.argv[1]).read_text();pathlib.Path(sys.argv[2]).write_text('-cp\n"'+s.replace('\\','\\\\').replace('"','\\"')+'"\norg.junit.runner.JUnitCore\ncom.metrolist.desktop.ui.screens.OfflineDeckPlayerSessionTest\n')
PY
if [[ "$mode" == --full-app ]]; then
    mkdir -m 700 "$root/fullprofile" "$root/fullfixture"
    python3 - "$root" <<'PYFULL'
import array,pathlib,sys,wave
root=pathlib.Path(sys.argv[1]); f=root/'fullfixture'
for name,step in [('a.wav',32),('b.wav',60)]:
    with wave.open(str(f/name),'wb') as w:
        w.setparams((1,2,8000,0,'NONE',''));a=array.array('h',(6000 if (i%step)<step//2 else -6000 for i in range(120000)))
        if sys.byteorder!='little':a.byteswap()
        w.writeframes(a.tobytes())
(f/'queue.m3u').write_text('#EXTM3U\n#EXTINF:15,One\na.wav\n#EXTINF:15,Two\nb.wav\n#EXTINF:15,Again\na.wav\n')
args=root/'java.args';args.write_text(args.read_text().split('org.junit.runner.JUnitCore')[0]+'com.metrolist.desktop.ui.screens.FullOfflineAppJourney\n')
PYFULL
fi
cmd=(env -i "PATH=$PATH" "LD_LIBRARY_PATH=${KAKALIST_TEST_X_LIBS:-}" LANG=C.UTF-8 "HOME=$root/home" "XDG_DATA_HOME=$root/data"
    "XDG_CONFIG_HOME=$root/config" "XDG_CACHE_HOME=$root/cache" "XDG_RUNTIME_DIR=$root/run" "PULSE_SERVER=unix:$root/server"
    "ALSA_CONFIG_PATH=$root/asound.conf" KAKALIST_TEST_PRIVATE_SESSION=1 "KAKALIST_TEST_SESSION_ROOT=$root" "KAKALIST_TEST_DECK_BIN=$KAKALIST_TEST_DECK_BIN"
    "KAKALIST_RUST_CATALOG_DIR=$root/fullprofile" "KAKALIST_RUST_OFFLINE_DECK_BIN=$KAKALIST_TEST_DECK_BIN"
    MALLOC_ARENA_MAX=2 SKIKO_RENDER_API=SOFTWARE_COMPAT "TMPDIR=$root/tmp"
    xvfb-run -a timeout 105 "$JAVA_HOME/bin/java" -Xmx1500m "-Duser.home=$root/home" "-Djava.io.tmpdir=$root/tmp" "@$root/java.args")
for pass in save restore; do
offset=$(stat -c %s "$root/capture.pcm")
# Same private library, newly launched original desktop backend JVM each pass.
if unshare -Urn sh -ec 'ip link set lo up' 2>/dev/null;then
    unshare -Urn sh -ec 'ip link set lo up; test -z "$(ip route show default)"; exec "$@"' sh "${cmd[@]:0:2}" "KAKALIST_TEST_SESSION_PASS=$pass" "${cmd[@]:2}" | tee "$root/result"
elif [[ "${GITHUB_ACTIONS:-}" == true ]]; then
    # GitHub Ubuntu may disable unprivileged namespaces. Enter a private netns, drop root BEFORE running the test.
    sudo -n unshare --net sh -ec 'ip link set lo up; test -z "$(ip route show default)"; u=$1;g=$2;shift 2;exec setpriv --reuid "$u" --regid "$g" --init-groups "$@"' sh "$(id -u)" "$(id -g)" "${cmd[@]:0:2}" "KAKALIST_TEST_SESSION_PASS=$pass" "${cmd[@]:2}" | tee "$root/result"
else
    echo 'A kernel-isolated network namespace is required (no host-network fallback).' >&2;exit 1
fi
if [[ "$mode" == --full-app ]];then grep -Fq "KAKALIST_FULL_APP_OK: $pass" "$root/result"
else grep -Fq 'KAKALIST_PLAYER_SESSION_OK:' "$root/result";grep -q '^OK (1 test)' "$root/result";fi
sleep 0.3
python3 - "$root/capture.pcm" "$offset" "$pass" <<'PYPCM'
import array,sys
with open(sys.argv[1],'rb') as f:
    f.seek(int(sys.argv[2]));data=f.read();a=array.array('h');a.frombytes(data[:len(data)//2*2])
if sys.byteorder!='little':a.byteswap()
loud=sum(abs(x)>300 for x in a);assert loud>1000,(sys.argv[3],loud)
print(f'{sys.argv[3]}_PCM_VERIFIED: {loud} non-silent samples')
PYPCM
done
sleep 0.3;kill "$capture";wait "$capture" || :;capture=
python3 - "$root/capture.pcm" <<'PY'
import array,pathlib,sys
a=array.array('h');a.frombytes(pathlib.Path(sys.argv[1]).read_bytes())
if sys.byteorder!='little':a.byteswap()
loud=sum(abs(x)>300 for x in a);peak=max(map(abs,a),default=0)
assert loud>1000,(loud,peak,len(a))
print(f'PRIVATE_AUDIO_VERIFIED: {loud} non-silent samples, peak {peak}')
PY
