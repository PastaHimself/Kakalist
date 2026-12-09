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
D="com/gradle/develocity-gradle-plugin/4.6.1/develocity-gradle-plugin-4.6.1"
DM="com/gradle/develocity/com.gradle.develocity.gradle.plugin/4.6.1/com.gradle.develocity.gradle.plugin-4.6.1"
DEVELOCITY={DM+".pom":"19327f68f212db14a5fc2697e0dc5f8c998d96d5e4dd8750f8038e50ebb59f99",
 D+".pom":"541e03c9ce73d7da7662f5f6c68cf9e2f632977a1b8f9e751af5eb7de7ab3ada",
 D+".module":"91ea35b08f468e093d0e7e16414be5481d723855b97d686ca5fbbbf6013ee114",
 D+".jar":"fb61c937faae81a533da88e538b2429b57966b00c047603580091f484d1e870e"}
def main(root,with_scan_plugin=False):
    root.mkdir(parents=True,exist_ok=False);repo=root/"repository"
    pins={**PINS,**(DEVELOCITY if with_scan_plugin else {})}
    for key,expected in pins.items():
        for attempt in range(2):
            try:
                with urllib.request.urlopen(BASE+key,timeout=20) as response:
                    u=urllib.parse.urlsplit(response.geturl())
                    if u.scheme!="https" or u.hostname not in {"plugins.gradle.org","plugins-artifacts.gradle.org"}:raise ValueError("unexpected plugin origin")
                    body=response.read((32 if key in DEVELOCITY else 1)*1024*1024+1)
                if hashlib.sha256(body).hexdigest()!=expected:raise ValueError("Gradle artifact SHA-256 mismatch")
                break
            except OSError:
                if attempt:raise
                time.sleep(2)
        out=repo/key;out.parent.mkdir(parents=True,exist_ok=True);out.write_bytes(body)
    # One private CI repo, scoped only to the two pinned module coordinates.
    script="""beforeSettings { settings ->
      settings.pluginManagement.repositories.exclusiveContent {
        forRepository { settings.pluginManagement.repositories.maven { url = new File(System.getenv('KAKALIST_FOOJAY_DIR'), 'repository').toURI() } }
        filter {
          includeModule 'org.gradle.toolchains.foojay-resolver-convention', 'org.gradle.toolchains.foojay-resolver-convention.gradle.plugin'
          includeModule 'org.gradle.toolchains', 'foojay-resolver'
        }
      }
    }
"""
    if with_scan_plugin:
        script=script.replace("filter {", "filter {\n          includeModule 'com.gradle.develocity', 'com.gradle.develocity.gradle.plugin'\n          includeModule 'com.gradle', 'develocity-gradle-plugin'")
    (root/"plugin.init.gradle").write_text(script)
    print(f"Verified {len(pins)} official Gradle plugin artifacts against pinned SHA-256")
if __name__=="__main__":main(pathlib.Path(sys.argv[1]),sys.argv[2:]==["--with-develocity"])
