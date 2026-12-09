#!/usr/bin/env python3
"""Fetch four exact upstream plugin artifacts on ephemeral CI; never change app repositories."""
import hashlib, pathlib, sys, time, urllib.parse, urllib.request
BASE="https://plugins.gradle.org/m2/"
G="org/gradle/toolchains/"
A="foojay-resolver-convention"
M=G+A+"/org.gradle.toolchains."+A+".gradle.plugin/1.0.0/org.gradle.toolchains."+A+".gradle.plugin-1.0.0"
F=G+"foojay-resolver/1.0.0/foojay-resolver-1.0.0"
PINS={M+".pom":"f133249a18754ae6a1d2701d00d849b1afba7b0683ddb5fc1b18a70071cec2fa",
      F+".pom":"9bc48b49e422d9edabc396ac18d8b041dfc22212d7fae8e35667d285d481029a",
      F+".module":"6190cf0e42e664c11e1ac0a785699ab02b549cea34392c679f36d8a2c550fcb9",
      F+".jar":"78b86a47dfdf7697c9bd15da78983fd80da7247d6e02fc106bdf07e0388b60a8"}
def main(root):
    root.mkdir(parents=True,exist_ok=False);repo=root/"repository"
    for key,expected in PINS.items():
        for attempt in range(2):
            try:
                with urllib.request.urlopen(BASE+key,timeout=20) as response:
                    u=urllib.parse.urlsplit(response.geturl())
                    if u.scheme!="https" or u.hostname not in {"plugins.gradle.org","plugins-artifacts.gradle.org"}:raise ValueError("unexpected plugin origin")
                    body=response.read(1024*1024+1)
                if hashlib.sha256(body).hexdigest()!=expected:raise ValueError("Gradle artifact SHA-256 mismatch")
                break
            except OSError:
                if attempt:raise
                time.sleep(2)
        out=repo/key;out.parent.mkdir(parents=True,exist_ok=True);out.write_bytes(body)
    # One private CI repo, scoped only to the two pinned module coordinates.
    (root/"plugin.init.gradle").write_text("""beforeSettings { settings ->
      settings.pluginManagement.repositories.exclusiveContent {
        forRepository { settings.pluginManagement.repositories.maven { url = new File(System.getenv('KAKALIST_FOOJAY_DIR'), 'repository').toURI() } }
        filter {
          includeModule 'org.gradle.toolchains.foojay-resolver-convention', 'org.gradle.toolchains.foojay-resolver-convention.gradle.plugin'
          includeModule 'org.gradle.toolchains', 'foojay-resolver'
        }
      }
    }
""")
    print("Verified 4 official Gradle plugin artifacts against pinned SHA-256")
if __name__=="__main__":main(pathlib.Path(sys.argv[1]))
