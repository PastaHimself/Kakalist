#!/usr/bin/env bash
set -euo pipefail
: "${KAKALIST_TEST_CLASSPATH:?}" "${KAKALIST_TEST_PLAYLIST_JNI:?}" "${JAVA_HOME:?}"
test -s "$KAKALIST_TEST_CLASSPATH";test -s "$KAKALIST_TEST_PLAYLIST_JNI"
tmp=$(mktemp -d);trap 'rm -rf -- "$tmp"' EXIT
setup='ip link set lo up; ip link add fixture0 type dummy; ip addr add 192.168.77.1/24 dev fixture0;ip link set fixture0 multicast on up;ip route add 224.0.0.0/4 dev fixture0;test -z "$(ip route show default)"; test "$(ls /sys/class/net | sort | tr "\n" " ")" = "fixture0 lo " || test "$(ip -o link show|wc -l)" = 2;'
cmd=(env -i "HOME=$tmp" "PATH=/usr/bin:/bin" KAKALIST_PRIVATE_CAST_LAN=1 "KAKALIST_TEST_PLAYLIST_JNI=$KAKALIST_TEST_PLAYLIST_JNI" "$JAVA_HOME/bin/java" "-Duser.home=$tmp" -cp "$(cat "$KAKALIST_TEST_CLASSPATH")" org.junit.runner.JUnitCore com.metrolist.shared.cast.RustFcastLanTest)
if unshare -Urn sh -ec 'ip link set lo up' 2>/dev/null;then
  unshare -Urn sh -ec "$setup"'exec "$@"' sh "${cmd[@]}"|tee "$tmp/result"
elif [[ "${GITHUB_ACTIONS:-}" == true ]] && sudo -n true;then
  sudo -n unshare --net sh -ec "$setup"'u=$1;g=$2;shift 2;exec setpriv --reuid "$u" --regid "$g" --init-groups "$@"' sh "$(id -u)" "$(id -g)" "${cmd[@]}"|tee "$tmp/result"
else echo 'Refusing to discover devices on host interfaces' >&2;exit 1;fi
grep -q 'PRIVATE_FCAST_LAN_OK' "$tmp/result";grep -q 'OK (1 test)' "$tmp/result"
