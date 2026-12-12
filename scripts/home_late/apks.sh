#!/bin/bash
set -euo pipefail
app=androidApp/build/outputs/apk/debug/androidApp-debug.apk
testapk=androidApp/build/outputs/apk/androidTest/debug/androidApp-debug-androidTest.apk
tools=$(find "$ANDROID_HOME/build-tools" -type f -name apksigner | sort -V | tail -1)
fingerprint() {
    "$tools" verify --print-certs "$1" |
        awk '/^(V[0-9]+ Signer:|Signer #[0-9]+) certificate SHA-256 digest:/ {print $NF}' | sort -u
}
sig=$(fingerprint "$app")
test_sig=$(fingerprint "$testapk")
[[ "$sig" =~ ^[0-9A-Fa-f]{64}$ ]]
test "$sig" = "$test_sig"
python3 -B - "$app" "$testapk" <<'PY'
from pathlib import Path
import json, sys, zipfile
for i, apk in enumerate(map(Path,sys.argv[1:])):
    package = "com.metrolist.music.debug" + (".test" if i else "")
    if json.loads((apk.parent/"output-metadata.json").read_text())["applicationId"] != package:
        raise ValueError("Unexpected package")
    with zipfile.ZipFile(apk) as z:
        dex = [z.read(n) for n in z.namelist() if n.endswith(".dex")]
        if any(b"LateHomeControl;" in d for d in dex) != bool(i):
            raise ValueError("Test seam isolation failed")
        if not i:
            if not all(any(marker in d for d in dex) for marker in (b"probe v3", b"HomeTiming$Capture", b"paintAtOrAfter=")):
                raise ValueError("Missing opt-in v3")
            for abi in ("arm64-v8a","x86_64"):
                z.getinfo("lib/"+abi+"/libkakalist_playlist_jni.so")
PY
{
    echo "API 35 x86_64 debug SwiftShader, generated offline fixtures; not a handset result"
    git rev-parse HEAD
    echo "base 1c8951f7a4b3cfa93bf876ea5f16bf21b77486e2; v3 overlay d156ff7744800d0805196d70edf44740b7147011"
    sha256sum "$app" "$testapk" scripts/home_late/v3.patch
} >"$1"
