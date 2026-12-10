#!/usr/bin/env python3
"""Fetch selected exact upstream plugin artifacts on ephemeral CI; never change app repositories."""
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
KOTLIN_MARKERS={
    # id: (exact upstream implementation, Maven Central POM SHA-256, Gradle Portal POM SHA-256).
    "org.jetbrains.kotlin.multiplatform":("kotlin-gradle-plugin","d8cddc3b217eaa25e1c3aeeb21a513c6ab68cde2fe76c337d3d73c1fe0e8dcdb","9b94b839ab8b75abea745a4421c9615337034264fc81cd1b5d575401e45ac7b9"),
    "org.jetbrains.kotlin.android":("kotlin-gradle-plugin","effd07a22c4909a546888d9988a38e7ccac232c1832fc2d3dea20eaf0bd80727","009f66bb0b62f204de3c47ad08600d8a80125cf9b686b48e98500576381ac672"),
    "org.jetbrains.kotlin.plugin.serialization":("kotlin-serialization","5bc92a485d9f338f16b5bd251ee519fc5098b523bdba429dcba409ec676fc327","2fb4961597a0df10fefec4a01a300c0de8311261e53fc01f4a8c8ac760218076"),
    "org.jetbrains.kotlin.plugin.compose":("compose-compiler-gradle-plugin","e3d070ebb7910452578628845974f3ae1d2106362ff8875b4f2509a141946ce9","8d53baa599068bbb48ce30a7cb7ccf869274e62e103d75cdb1a0cb8f3c2dbad7"),
}
def kotlin_marker(repo,plugin):
    import xml.etree.ElementTree as ET
    impl,central,portal=KOTLIN_MARKERS[plugin]
    origins=[("https://repo.maven.apache.org/maven2/","repo.maven.apache.org",central),(BASE,"plugins.gradle.org",portal)]
    artifact=plugin+".gradle.plugin"
    path=f"{plugin.replace('.','/')}/{artifact}/2.5.0/{artifact}-2.5.0.pom"
    for n,(origin,host,digest) in enumerate(origins):
        try:
            with urllib.request.urlopen(origin+path,timeout=15) as r:
                u=urllib.parse.urlsplit(r.geturl())
                if (u.scheme,u.hostname)!=("https",host):raise ValueError("unexpected marker origin")
                b=r.read(16385)
            if len(b)>16384 or hashlib.sha256(b).hexdigest()!=digest:raise ValueError("Kotlin marker digest mismatch")
            tree=ET.fromstring(b);deps=tree.findall("{*}dependencies/{*}dependency")
            if len(deps)!=1 or [deps[0].findtext("{*}"+k) for k in ("groupId","artifactId","version")]!=["org.jetbrains.kotlin",impl,"2.5.0"]:raise ValueError("unexpected Kotlin marker implementation")
            target=repo/path;target.parent.mkdir(parents=True,exist_ok=True);target.write_bytes(b);return
        except OSError:
            if n==len(origins)-1:raise

def main(root,with_scan_plugin=False,with_kotlin_marker=False,with_android_marker=False):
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
    selected=[plugin for plugin in KOTLIN_MARKERS if (with_android_marker if plugin=="org.jetbrains.kotlin.android" else with_kotlin_marker)]
    for plugin in selected:
        kotlin_marker(repo,plugin)
        script=script.replace("filter {", f"filter {{\n          includeModule '{plugin}', '{plugin}.gradle.plugin'")
    (root/"plugin.init.gradle").write_text(script)
    print(f"Verified {len(pins)+len(selected)} official plugin artifacts against pinned SHA-256")
if __name__=="__main__":
    import argparse
    ap=argparse.ArgumentParser();ap.add_argument("root",type=pathlib.Path);ap.add_argument("--with-develocity",action="store_true");ap.add_argument("--with-kotlin-marker",action="store_true");ap.add_argument("--with-android-marker",action="store_true");a=ap.parse_args()
    main(a.root,a.with_develocity,a.with_kotlin_marker,a.with_android_marker)
