"""Prepare and independently verify unsigned *test-only* native app bundles. No signing, installing or uploading."""
import argparse,hashlib,json,os,plistlib,re,stat,tempfile,subprocess,sys,zipfile
from pathlib import Path
def sha(b):return hashlib.sha256(b).hexdigest()
def safe(rel):return not rel.startswith("/") and "\\" not in rel and not any(v in (".","..","") for v in rel.split("/")) and ":" not in rel
def exe_name():
    if sys.platform=="darwin":return "Kakalist Offline.app/Contents/MacOS/kakalist-desktop"
    return "kakalist-desktop.exe" if os.name=="nt" else "kakalist-desktop"
def metadata(root,host):
    p=subprocess.run(["cargo","metadata","--locked","--format-version=1","--filter-platform",host],cwd=root,capture_output=True,check=True)
    return json.loads(p.stdout)
def files(bin,rev,host,meta,root):
    assert re.fullmatch(r"[0-9a-f]{40}",rev) and re.fullmatch(r"[a-z0-9_]+(?:-[a-z0-9_]+)+",host)
    exe=exe_name();data={exe:bin.read_bytes(),"LICENSE":(root.parents[1]/"LICENSE").read_bytes(),"README.txt":(root/"README.md").read_bytes(),"Cargo.lock":(root/"Cargo.lock").read_bytes()}
    if sys.platform=="darwin":
        data["Kakalist Offline.app/Contents/Info.plist"]=plistlib.dumps({"CFBundleName":"Kakalist Offline","CFBundleDisplayName":"Kakalist Offline","CFBundleExecutable":"kakalist-desktop","CFBundleIdentifier":"dev.kakalist.offline.qa","CFBundlePackageType":"APPL","CFBundleShortVersionString":"0.1.0","CFBundleVersion":"1","NSHighResolutionCapable":True})
    data["START.txt"]=(f"Unsigned development GUI, {host}. Extract the whole archive.\nStart {exe}. On macOS the .app wrapper is also included. Do not bypass OS security warnings.\nNo administrator access, updater, file association, signing, installation or account required. Keyboard: F2 enter local playlist path, Enter import, arrows select, Enter play, Space pause, R restore paused. Optional explicit public search F8.\nPrivate default data folder: Linux XDG data / kakalist-rust; Windows LOCALAPPDATA / kakalist-rust; macOS ~/Library/Application Support/kakalist-rust. Replacing this executable does not remove your data. Store the previous binary separately for rollback. No compatibility is promised for a new data format an older release does not understand.\nCorresponding project source: https://github.com/PastaHimself/Kakalist/tree/{rev}/rust\nAdditional exact sources are identified by version and registry digest in THIRD-PARTY.json and Cargo.lock. No release certification or redistribution clearance is implied by a QA package.\n").encode()
    for line in (root/"licenses/spdx/SHA256SUMS").read_text().splitlines():
        expected,fn=line.split(); assert safe(fn) and sha((root/"licenses/spdx"/fn).read_bytes())==expected,fn
    ids={n["id"] for n in meta["resolve"]["nodes"]}; packages=[]
    lock=__import__("tomllib").loads(data["Cargo.lock"].decode());digests={(p["name"],p["version"]):p.get("checksum") for p in lock["package"]}
    for p in sorted((p for p in meta["packages"] if p["id"] in ids and p.get("source")),key=lambda q:(q["name"],q["version"])):
        name,version,lic=p['name'],p['version'],p.get("license");assert lic and re.fullmatch(r"[A-Za-z0-9_-]+",name),name
        ids2=[w for w in re.findall(r"[A-Za-z0-9][A-Za-z0-9.+-]*",lic) if w not in ("AND","OR","WITH")]
        for x in ids2:
            key=f"licenses/spdx/{x}.txt"; data.setdefault(key,(root/key).read_bytes())
        crate=Path(p["manifest_path"]).parent; declared=p.get("license_file")
        notices=[]
        for f in crate.rglob("*"):
            if not f.is_file() or f.is_symlink():continue
            n=f.name.lower(); rel=f.relative_to(crate).as_posix()
            if any(part in ("target",".git") for part in Path(rel).parts):continue
            if not (f== (crate/declared if declared else None) or re.match(r"^(license|licence|copying|copyright|notice|unlicense|ofl|ufl)([-._ ].*)?$",n) or name=="epaint_default_fonts" and rel.startswith("fonts/") and n.endswith(".txt")):continue
            if f.stat().st_size>2_000_000 or f.suffix.lower() not in ("",".txt",".md",".rst",".html",".license") and not n.startswith(("license-","license.")):continue
            b=f.read_bytes()
            if b"\0" in b:continue
            digest=sha(b);data.setdefault("licenses/by-sha256/"+digest+".txt",b);notices.append([rel,digest])
        if name=="epaint_default_fonts":assert {"fonts/UFL.txt","fonts/OFL.txt","fonts/emoji-icon-font-mit-license.txt","fonts/Hack-Regular.txt"}<={n for n,_ in notices}
        digest=digests[name,version];assert digest and len(digest)==64
        packages.append(dict(name=name,version=version,license=lic,authors=p.get("authors",[]),source=f"https://static.crates.io/crates/{name}/{name}-{version}.crate",source_sha256=digest,notices=sorted(notices)))
    assert packages
    data["THIRD-PARTY.json"]=(json.dumps({"scope":"Locked target Cargo resolution, including build dependencies; published notices and standard SPDX texts, not distribution certification.","spdx_source":"https://github.com/spdx/license-list-data/tree/cc4fe1ac462bd3ad3c81a07234baf7d9541ee871/text","packages":packages},sort_keys=True,indent=2,ensure_ascii=False)+"\n").encode()
    manifest={"format":1,"revision":rev,"target":host,"exe":exe,"sha256":{n:sha(b) for n,b in sorted(data.items())}}
    data["manifest.json"]=(json.dumps(manifest,sort_keys=True,indent=2)+"\n").encode();return data
def bundle(path,data):
    with zipfile.ZipFile(path,"x",compression=zipfile.ZIP_DEFLATED,compresslevel=5) as z:
        for n,b in sorted(data.items()):
            assert safe(n);e=zipfile.ZipInfo(n,(1980,1,1,0,0,0));e.create_system=3;e.external_attr=(stat.S_IFREG|(0o755 if n==exe_name() else 0o644))<<16;e.compress_type=zipfile.ZIP_DEFLATED;z.writestr(e,b)
def unpack(path,out,rev,target):
    out.mkdir();seen=set()
    with zipfile.ZipFile(path) as z:
        assert len(z.namelist())==len(set(z.namelist()));m=json.loads(z.read("manifest.json"));assert m['format']==1 and m['revision']==rev and m['target']==target and m['exe']==exe_name()
        assert set(z.namelist())==set(m['sha256'])|{'manifest.json'}
        for i in z.infolist():
            n=i.filename;assert safe(n) and stat.S_ISREG(i.external_attr>>16) and n.casefold() not in seen;seen.add(n.casefold())
            b=z.read(i)
            if n!="manifest.json":assert sha(b)==m["sha256"][n]
            to=out/n;to.parent.mkdir(parents=True,exist_ok=True)
            with to.open("xb") as f:f.write(b)
            to.chmod(0o755 if n==m['exe'] else 0o644)
        pkg=json.loads(z.read("THIRD-PARTY.json"))['packages'];assert any(p["name"]=="rodio" for p in pkg) and any(p["name"]=="eframe" for p in pkg)
    return out/exe_name()
def main():
    ap=argparse.ArgumentParser();ap.add_argument("binary",type=Path);ap.add_argument("output",type=Path);ap.add_argument("revision");ap.add_argument("target");args=ap.parse_args()
    root=Path(__file__).resolve().parents[1];out=args.output.resolve();out.mkdir(parents=True,exist_ok=True)
    data=files(args.binary,args.revision,args.target,metadata(root,args.target),root)
    archive=out/("kakalist-native-dev-"+args.target+".zip");bundle(archive,data)
    digest=sha(archive.read_bytes());(out/(archive.name+".sha256")).write_text(digest+"  "+archive.name+"\n",encoding="ascii")
    with tempfile.TemporaryDirectory(dir=out) as td:
        again=Path(td)/"second.zip";bundle(again,data);assert sha(again.read_bytes())==digest
    exe=unpack(archive,out/"unpacked",args.revision,args.target)
    assert sha(exe.read_bytes())==sha(args.binary.read_bytes())
    assert subprocess.check_output([str(exe),"--build-info"],timeout=10,text=True).strip()=="KAKALIST_DESKTOP_BUILD 1 0.1.0 normal"
    print("Verified unpacked GUI:",args.target,"archive SHA256",digest,"bytes",archive.stat().st_size,"notices",len(data)-1)
if __name__=="__main__":main()
