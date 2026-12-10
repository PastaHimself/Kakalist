"""Seed only the already-pinned Maven inputs to the normal native FFmpeg build.

Maven Central sometimes throttles the runner after FFmpeg has already compiled.
Use its public Google-hosted mirror when needed; the committed SHA-256 must match.
No substitution for the native build, JNI checks, or application tests.
"""
import hashlib
import json
import pathlib
import shutil
import sys
import tempfile
import urllib.error
import urllib.request

pins = json.loads(pathlib.Path("scripts/ffmpeg/config.json").read_text())["jars"]
directory = pathlib.Path(sys.argv[1])
directory.mkdir(parents=True, exist_ok=True)
for name in ("linux-x86_64", "ffmpeg-java", "javacpp-java"):
    data = pins[name]
    original = data["url"]
    root = "https://repo.maven.apache.org/maven2/"
    if not original.startswith(root):
        raise RuntimeError(f"unexpected Maven origin for {name}")
    dest = directory / original.rsplit("/", 1)[1]
    def valid(file):
        with file.open("rb") as f:
            return hashlib.file_digest(f, "sha256").hexdigest() == data["sha256"]
    if dest.is_file() and valid(dest):
        continue
    with tempfile.TemporaryDirectory(dir=directory) as tmp:
        part = pathlib.Path(tmp) / "jar"
        for url in (original, "https://maven-central.storage-download.googleapis.com/maven2/" + original[len(root):]):
            try:
                with urllib.request.urlopen(url, timeout=90) as response, part.open("wb") as out:
                    shutil.copyfileobj(response, out)
            except (urllib.error.URLError, OSError) as error:
                print(f"{name}: {error}", file=sys.stderr)
                continue
            if not valid(part):
                raise RuntimeError(f"SHA-256 mismatch: {name}")
            part.replace(dest)
            print(f"Verified {name}")
            break
        else:
            raise RuntimeError(f"could not retrieve pinned {name}")
