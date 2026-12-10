#!/usr/bin/env python3
"""Build a real Room v69 DDL fixture, import only synthetic rows, and verify through the shipped CLI."""
import hashlib, json, os, pathlib, shutil, sqlite3, subprocess, sys, tempfile

ROOT=pathlib.Path(__file__).resolve().parents[3]
SCHEMA=json.loads((ROOT/"shared/schemas/com.metrolist.shared.db.MusicDatabase/69.json").read_text())["database"]
EXE=pathlib.Path(sys.argv[1]).resolve()
def require(ok, msg):
    if not ok: raise AssertionError(msg)
def insert(c, table, **values):
    # Populate only columns the original Room DDL marks required with no default.
    for _,name,typ,must,default,_ in c.execute("PRAGMA table_info("+table+")"):
        if name not in values and must and default is None: values[name]=0 if typ=="INTEGER" else ""
    cols=",".join('['+k+']' for k in values)
    c.execute("INSERT INTO "+table+"("+cols+") VALUES("+",".join("?"*len(values))+")",list(values.values()))
def fixture(path):
    c=sqlite3.connect(path)
    for t in SCHEMA["entities"]:
        c.execute(t["createSql"].replace('${TABLE_NAME}',t["tableName"]))
    for t in SCHEMA["entities"]:
        for i in t.get("indices",[]): c.execute(i["createSql"].replace('${TABLE_NAME}',t["tableName"]))
    for v in SCHEMA.get("views",[]): c.execute(v["createSql"].replace('${VIEW_NAME}',v["viewName"]))
    for q in SCHEMA["setupQueries"]:c.execute(q)
    c.execute("PRAGMA user_version=69")
    # Local/liked/saved relationships, plus records that must NOT cross the boundary.
    for id,title,member,liked in [
        ("s1","曲 🎵",None,0),("s2","Second",None,0),("s3","Liked only",None,1),
        ("s4","Album only",None,0),("s5","Saved",0,0),("HISTORY_ONLY_PRIVATE","Secret play",None,0)]:
        insert(c,"song",id=id,title=title,inLibrary=member,liked=liked,libraryAddToken="PRIVATE_SYNC_TOKEN",totalPlayTime=9999)
    for id,name in [("a","Artist雪"),("b","Artist B"),("PRIVATE_UNRELATED_ARTIST","Secret")]:insert(c,"artist",id=id,name=name)
    insert(c,"playlist",id="p",name="Saved 🌲",bookmarkedAt=0,remoteHeader="PRIVATE_ACCOUNT_COOKIE")
    insert(c,"playlist",id="p2",name="PRIVATE_CACHED_PLAYLIST")
    insert(c,"album",id="al",title="Album",inLibrary=0)
    insert(c,"album",id="direct",title="Direct album association")
    c.execute("UPDATE song SET duration=73,albumId='direct' WHERE id='s1'")
    insert(c,"album",id="PRIVATE_ALBUM",title="Unrelated")
    for i,s,pos in [(55,"s1",2),(11,"s1",0),(22,"s2",0)]:insert(c,"playlist_song_map",id=i,playlistId="p",songId=s,position=pos,pendingAccountKey="PRIVATE_SYNC_CONTEXT")
    insert(c,"playlist_song_map",id=99,playlistId="p2",songId="HISTORY_ONLY_PRIVATE",position=0)
    for s,a,pos in [("s1","b",0),("s1","a",1),("HISTORY_ONLY_PRIVATE","PRIVATE_UNRELATED_ARTIST",0)]:insert(c,"song_artist_map",songId=s,artistId=a,position=pos)
    insert(c,"song_album_map",songId="s4",albumId="al",index=7)
    insert(c,"album_artist_map",albumId="al",artistId="a",order=2)
    insert(c,"search_history",query="PRIVATE_SEARCH_TERM")
    c.commit();c.close()
if len(sys.argv)==3 and sys.argv[1]=="--prepare":
    path=pathlib.Path(sys.argv[2])
    if path.exists():raise SystemExit("refusing existing destination")
    fixture(path);sys.exit(0)
with tempfile.TemporaryDirectory(prefix="kakalist-room-fixture-") as tmp:
    base=pathlib.Path(tmp);profile=base/"private-profile";src=base/"fixture ?# 雪.db";fixture(src)
    env={"PATH":os.environ["PATH"],"HOME":str(base),"KAKALIST_LIBRARY_DIR":str(profile)}
    def cli(*args,ok=True):
        r=subprocess.run([str(EXE),"library","room",*map(str,args)],capture_output=True,text=True,env=env,timeout=25)
        require((r.returncode==0)==ok,(args,r.returncode,r.stdout,r.stderr))
        return r.stdout
    sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest() # Synthetic test files only.
    before=sha(src);cli("import","day1",src);target=profile/"room-day1.sqlite";after=sha(target)
    require(sha(src)==before and not list(base.glob("*.db-*")),"source changed")
    require(target.stat().st_mode&0o777==0o600 and profile.stat().st_mode&0o777==0o700,"profile permissions")
    require(cli("list")=="day1\n","list across restart")
    def page(**over):
        obj={"v":1,"kind":"catalogs","catalog":"","id":"","offset":0,"limit":40,**over}
        return subprocess.run([str(EXE),"bridge-catalog-v1"],input=json.dumps(obj),text=True,capture_output=True,env=env,timeout=6)
    require(json.loads(page().stdout)["rows"]==[["day1","day1","day1",""]],"catalog discovery")
    req={"kind":"tracks","catalog":"day1","id":"p","limit":2}
    part=json.loads(page(**req).stdout);end=json.loads(page(**req,offset=2).stdout)
    require(part["more"] and not end["more"] and [(r[0],r[1]) for r in part["rows"]+end["rows"]]==[("11","s1"),("22","s2"),("55","s1")],"occurrence-aware pagination")
    for bad in [dict(kind="sync"),dict(catalog="../raw"),dict(limit=65),dict(offset=999999),dict(extra="raw")]:
        require(page(**bad).returncode!=0,"invalid bridge query accepted")
    no=base/"nonexistent";bad=subprocess.run([str(EXE),"bridge-catalog-v1"],input="{}",text=True,capture_output=True,env={**env,"KAKALIST_LIBRARY_DIR":str(no)})
    require(bad.returncode and not no.exists(),"browse created profile")

    rows=lambda *a:[json.loads(line) for line in cli(*a).splitlines()]
    require(rows("playlists","day1")==[["p","Saved 🌲"]],"saved playlists only")
    require(rows("tracks","day1","p")==[[11,0,"s1","曲 🎵"],[22,0,"s2","Second"],[55,2,"s1","曲 🎵"]],"occurrences, ties, Unicode")
    require(rows("song-artists","day1","s1")==[[0,"b","Artist B"],[1,"a","Artist雪"]],"artist order")
    require(rows("album-tracks","day1","al")==[[7,"s4","Album only"]],"album order")
    require(rows("song-detail","day1","s1")==[["s1","曲 🎵",0,73,"direct"]],"direct album hint and duration")
    require("direct" in {x[0] for x in rows("albums","day1")},"direct album missing")
    require(rows("album-artists","day1","al")==[[2,"a","Artist雪"]],"album artists")
    require({x[0] for x in rows("songs","day1")}=={"s1","s2","s3","s4","s5"},"library scope")
    require(b"PRIVATE_" not in target.read_bytes() and b"HISTORY_ONLY" not in target.read_bytes(),"excluded private data copied")
    with sqlite3.connect(target) as c:
        require(c.execute("PRAGMA user_version").fetchone()==(1,),"version")
        require(c.execute("PRAGMA foreign_key_check").fetchall()==[],"foreign keys")
    cli("import","day1",src,ok=False);cli("import","../escape",src,ok=False)
    for num,sql in enumerate(["PRAGMA user_version=68","UPDATE room_master_table SET identity_hash='wrong'","UPDATE playlist_song_map SET songId='missing' WHERE id=11","UPDATE song SET title=CAST(X'80FF' AS BLOB) WHERE id='s1'","UPDATE song SET title=printf('%018000d',1) WHERE id='s1'","ALTER TABLE artist RENAME TO raw_artist; CREATE VIEW artist AS SELECT * FROM raw_artist"]):
        bad=base/f"malformed{num}.db";shutil.copyfile(src,bad)
        with sqlite3.connect(bad) as c:c.executescript(sql)
        cli("import",f"bad{num}",bad,ok=False)
    side=pathlib.Path(str(src)+"-wal");side.touch();cli("import","live",src,ok=False);side.unlink()
    link=base/"symlink.db";link.symlink_to(src);cli("import","symlink",link,ok=False)
    require(sha(src)==before and sha(target)==after and cli("list")=="day1\n","rollback or immutability")
    require(not list(profile.glob("*.partial")) and len(list(profile.iterdir()))==1,"partial file leaked")
    # Two independent processes may race the same new name: exactly one publishes, never overwrites.
    args=[str(EXE),"library","room","import","race",str(src)]
    ps=[subprocess.Popen(args,env=env,stdout=subprocess.PIPE,stderr=subprocess.PIPE) for _ in range(2)]
    for proc in ps:proc.communicate(timeout=25)
    require(sorted(p.returncode for p in ps)==[0,1],"atomic publish race")
    require(rows("tracks","race","p")==rows("tracks","day1","p") and sha(target)==after,"race changed prior export")
    # Existing local M3U user path must coexist without confusing any SQLite file for an M3U library.
    m3u=base/"music.m3u";m3u.write_text("#EXTM3U\naudio.wav\n")
    subprocess.run([str(EXE),"library","import",str(m3u)],env=env,capture_output=True,check=True)
    old=subprocess.run([str(EXE),"library","list"],env=env,capture_output=True,text=True,check=True)
    require(len(old.stdout.splitlines())==1 and "music" in old.stdout and "room-" not in old.stdout,"M3U listing regression")
    require(cli("list")=="day1\nrace\n","catalog listing regression")
    print("Room v69 catalog: 25-table synthetic schema, positive CLI/restart/order/privacy + 10 rejection/rollback cases, concurrent no-overwrite publication and legacy M3U coexistence passed.")
    # Official app path: read the generic ZIP, but persist only the saved-catalog projection.
    import warnings, zipfile, struct
    archive=base/"app.zip"
    raw=src.read_bytes()
    # Settings are deliberately invalid JSON. Their content must not be required or persisted.
    settings=b"PRIVATE_SETTING_SECRET-not-processed"
    def write_backup(manifest=None, db=raw, duplicates=(),omit=(), compression=zipfile.ZIP_DEFLATED):
        entries=[("backup.json",manifest if manifest is not None else b'{"platform":"DESKTOP","databaseVersion":69}'),("song.db",db),("settings.json",settings)]
        with warnings.catch_warnings(),zipfile.ZipFile(archive,"w",compression=compression) as z:
            warnings.simplefilter("ignore",UserWarning)
            for name,data in entries+list(duplicates):
                if name not in omit:z.writestr(name,data)
    for platform in ("DESKTOP","ANDROID","IOS"):
        manifest={"platform":platform,"databaseVersion":69}
        if platform=="ANDROID":manifest["formatVersion"]=2
        write_backup(json.dumps(manifest).encode(),compression=zipfile.ZIP_STORED if platform=="IOS" else zipfile.ZIP_DEFLATED)
        original=sha(archive);cli("import-backup",platform,archive)
        require(sha(archive)==original and rows("tracks",platform,"p")==rows("tracks","day1","p"),"app export parity")
        require(b"PRIVATE_" not in (profile/("room-"+platform+".sqlite")).read_bytes(),"excluded field persisted")
    def rejected():
        before=sorted(p.name for p in profile.iterdir());h=sha(target)
        cli("import-backup","invalid",archive,ok=False)
        require(before==sorted(p.name for p in profile.iterdir()) and h==sha(target),"failed import leaked output")
    for invalid in [b'{"platform":"DESKTOP","databaseVersion":68}', b'{"formatVersion":3,"platform":"IOS","databaseVersion":69}',b'{"platform":"WEB","databaseVersion":69}',b'{"platform":"IOS","platform":"DESKTOP","databaseVersion":69}',b'not json', b'{}']:
        write_backup(invalid);rejected()
    for bad in [{"duplicates":[("../song.db",b"x")]},{"duplicates":[("song.db",raw)]},{"omit":["settings.json"]},{"db":b"not a sqlite snapshot"},{"db":raw[:18]+b'\x02\x02'+raw[20:]},{"compression":zipfile.ZIP_BZIP2},{"manifest":b"x"*(65536+1)}]:
        write_backup(**bad);rejected()
    # Unknown exact member names and local/central ambiguity (individually, exactly three members).
    write_backup(); good=archive.read_bytes()
    for changed in [good.replace(b"settings.json",b"settings.JSON"),good.replace(b"settings.json",b"settings.JSON",1),good+b"x",good[:-10]]:
        archive.write_bytes(changed);rejected()
    # Synthetic CRC mismatch confined to the DB entry.
    write_backup(compression=zipfile.ZIP_STORED);good=archive.read_bytes();n=good.index(raw);b=bytearray(good);b[n+1024]^=1;archive.write_bytes(b);rejected()
    # A huge claim is rejected from metadata before decompression; bytes on disk stay tiny.
    write_backup();data=bytearray(archive.read_bytes());pos=data.find(b"PK\x01\x02")
    while pos!=-1:
        ns,es,cs=struct.unpack_from("<HHH",data,pos+28)
        if data[pos+46:pos+46+ns]==b"song.db":struct.pack_into("<I",data,pos+24,150*1024**2);break
        pos=data.find(b"PK\x01\x02",pos+46+ns+es+cs)
    archive.write_bytes(data);rejected()
    write_backup();cli("import-backup","day1",archive,ok=False);require(sha(target)==after,"existing catalog overwritten")
    print("App backup: three platform tags, both canonical ZIP methods, strict bounds & exclusions, corruption/rejection cleanup and no-overwrite passed.")
