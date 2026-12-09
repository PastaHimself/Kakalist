#!/usr/bin/env bash
# Install only into the ephemeral fork runner, not into the system image.
set -euo pipefail
[[ "$(uname -s)" == Darwin && -n "${GITHUB_ENV:-}" && -n "${RUNNER_TEMP:-}" ]]
case "$(uname -m)" in
 x86_64) arch=x64; digest=b4b96fb7b9babd1b4faab1238e1835d0d7dd77b0690d220643c749a9ac00db36;;
 arm64) arch=aarch64; digest=248353ea41be39d5d2c1c67c7ce0ae4d1668966aacd0c5308464bc1be42f677b;;
 *) exit 2;;
esac
file="OpenJDK25U-jdk_${arch}_mac_hotspot_25.0.5.1_2.tar.gz"
root=$(mktemp -d "$RUNNER_TEMP/kakalist-jdk.XXXXXX")
curl -fsSL --retry 2 --proto '=https' --proto-redir '=https' --max-time 180 "https://github.com/adoptium/temurin25-binaries/releases/download/jdk-25.0.5.1%2B2/$file" -o "$root/jdk.tgz"
( cd "$root"; printf '%s  jdk.tgz\n' "$digest" | shasum -a 256 -c - )
mkdir "$root/unpacked"; tar -xzf "$root/jdk.tgz" -C "$root/unpacked"
# BSD find does not implement GNU -quit on all supported Apple runners.
javas=("$root"/unpacked/*/Contents/Home/bin/java)
[[ ${#javas[@]} == 1 && -x "${javas[0]}" ]]; java=${javas[0]}; home=${java%/bin/java}
"$java" -version 2>&1 | grep -F '25.0.5.1'
printf 'JAVA_HOME=%s\n' "$home" >> "$GITHUB_ENV"
printf '%s/bin\n' "$home" >> "$GITHUB_PATH"
