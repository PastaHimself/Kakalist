#!/bin/bash
set -euo pipefail
# Keep #11's signer, ABI, DEX and package checks. No file paths in retained evidence.
bash scripts/home_late/apks.sh "$RUNNER_TEMP/verified-sampler-build.txt"
mkdir "$RUNNER_TEMP/late-proof"
python3 -B - <<'PY'
from pathlib import Path
import hashlib, json, os, re, zipfile

head = os.environ["SAMPLER_HEAD"]
if not re.fullmatch("[0-9a-f]{40}", head):
    raise ValueError("Unexpected revision")
hashes = {"head": head}
for label, path in (("app","debug/androidApp-debug.apk"), ("test","androidTest/debug/androidApp-debug-androidTest.apk")):
    apk = Path("androidApp/build/outputs/apk") / path
    with zipfile.ZipFile(apk) as archive:
        dex = [archive.read(n) for n in archive.namelist() if n.endswith(".dex")]
        for marker in (b"/perf/ArtStacks;", b"/perf/HomeSampler;", b"/perf/LateHomeControl;"):
            if any(marker in d for d in dex) != (label == "test"):
                raise ValueError("Unexpected DEX ownership")
    hashes[label] = hashlib.sha256(apk.read_bytes()).hexdigest()
(Path(os.environ["RUNNER_TEMP"]) / "late-proof/build.json").write_text(json.dumps(hashes))
PY
