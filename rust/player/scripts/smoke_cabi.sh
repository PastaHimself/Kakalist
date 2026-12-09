#!/usr/bin/env bash
set -euo pipefail
libdir=$(cd "${1:?pass the directory containing the compiled dynamic library}" && pwd)
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
"${CC:-cc}" -std=c11 -Wall -Wextra -Werror -I "$root/capi/include" "$root/capi/tests/consumer.c" -L "$libdir" -Wl,-rpath,"$libdir" -lkakalist_playlist_c -o "$work/consumer"
"$work/consumer"
