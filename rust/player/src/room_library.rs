//! Explicit read-only import of the saved music catalog; NEVER copy raw Room pages or account data.
use crate::library::Library;
use rusqlite::{
    limits::Limit,
    params_from_iter,
    types::{Value, ValueRef},
    Connection, OpenFlags,
};
use std::{
    ffi::OsString,
    fmt::Write as _,
    fs::{self, File, OpenOptions},
    io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

type R<T> = Result<T, Box<dyn std::error::Error>>;
const ROOM_VERSION: i64 = 69;
const ROOM_ID: &str = "1bec83ca2ed6d6a123d06586bbac8e08";
const OUR_FORMAT: i64 = 1;
const APP_ID: i64 = 0x4b4b4c42;
const MAX_ROWS: usize = 250_000;
const MAX_BYTES: usize = 64 * 1024 * 1024;
// Select only explicitly saved/liked records or catalog metadata needed by those records. CTEs
// are local, fixed queries. History-only, cached/recommended and unrelated entities are excluded.
const SCOPE:&str = "WITH saved_p(id) AS (SELECT id FROM playlist WHERE bookmarkedAt IS NOT NULL),
 saved_al(id) AS (SELECT id FROM album WHERE inLibrary IS NOT NULL OR bookmarkedAt IS NOT NULL OR likedDate IS NOT NULL),
 saved_s(id) AS (SELECT id FROM song WHERE inLibrary IS NOT NULL OR liked!=0
 UNION SELECT songId FROM playlist_song_map WHERE playlistId IN saved_p
 UNION SELECT songId FROM song_album_map WHERE albumId IN saved_al),
 take_al(id) AS (SELECT id FROM saved_al UNION SELECT albumId FROM song_album_map WHERE songId IN saved_s UNION SELECT albumId FROM song WHERE id IN saved_s AND albumId IS NOT NULL),
 take_ar(id) AS (SELECT id FROM artist WHERE bookmarkedAt IS NOT NULL UNION SELECT artistId FROM song_artist_map WHERE songId IN saved_s
 UNION SELECT artistId FROM album_artist_map WHERE albumId IN take_al) ";
struct Spec(&'static str, &'static str, &'static str, usize);
const COPY:&[Spec]=&[
 Spec("song","id TEXT PRIMARY KEY,title TEXT NOT NULL,liked INTEGER NOT NULL,duration INTEGER NOT NULL,albumHint TEXT","SELECT id,title,liked!=0,duration,albumId FROM song WHERE id IN saved_s",5),
 Spec("artist","id TEXT PRIMARY KEY,name TEXT NOT NULL","SELECT id,name FROM artist WHERE id IN take_ar",2),
 Spec("album","id TEXT PRIMARY KEY,title TEXT NOT NULL","SELECT id,title FROM album WHERE id IN take_al",2),
 Spec("playlist","id TEXT PRIMARY KEY,name TEXT NOT NULL","SELECT id,name FROM playlist WHERE id IN saved_p",2),
 Spec("song_artist_map","songId TEXT NOT NULL REFERENCES song,artistId TEXT NOT NULL REFERENCES artist,position INTEGER NOT NULL,PRIMARY KEY(songId,artistId)","SELECT songId,artistId,position FROM song_artist_map WHERE songId IN saved_s",3),
 Spec("song_album_map","songId TEXT NOT NULL REFERENCES song,albumId TEXT NOT NULL REFERENCES album,position INTEGER NOT NULL,PRIMARY KEY(songId,albumId)","SELECT songId,albumId,[index] FROM song_album_map WHERE songId IN saved_s",3),
 Spec("album_artist_map","albumId TEXT NOT NULL REFERENCES album,artistId TEXT NOT NULL REFERENCES artist,position INTEGER NOT NULL,PRIMARY KEY(albumId,artistId)","SELECT albumId,artistId,[order] FROM album_artist_map WHERE albumId IN take_al",3),
 Spec("playlist_song_map","occurrence INTEGER PRIMARY KEY,playlistId TEXT NOT NULL REFERENCES playlist,songId TEXT NOT NULL REFERENCES song,position INTEGER NOT NULL","SELECT id,playlistId,songId,position FROM playlist_song_map WHERE playlistId IN saved_p",4),
];
fn catalog_path(root: &Path, name: &str) -> R<PathBuf> {
    if name.is_empty()
        || name.len() > 48
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    {
        return Err(
            "catalog name must be 1–48 ASCII letters, digits, hyphens or underscores".into(),
        );
    }
    Ok(root.join(format!("room-{name}.sqlite")))
}
fn offline(p: &Path) -> R<fs::Metadata> {
    let meta = fs::symlink_metadata(p)?;
    if !meta.file_type().is_file() || meta.len() == 0 || meta.len() > 512 * 1024 * 1024 {
        return Err("expected a standalone regular database up to 512 MiB".into());
    }
    for ext in ["-wal", "-shm", "-journal"] {
        let mut side = p.as_os_str().to_owned();
        side.push(ext);
        match fs::symlink_metadata(side) {
            Ok(_) => {
                return Err(
                    "database has live journal sidecars; use a closed exported snapshot".into(),
                )
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(meta)
}
fn read_only(p: &Path) -> R<Connection> {
    let real = fs::canonicalize(p)?;
    let raw = real.to_str().ok_or("use a UTF-8 snapshot path")?;
    let mut uri = String::from("file:");
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b':' | b'-' | b'_' | b'.') {
            uri.push(b.into())
        } else {
            write!(uri, "%{b:02X}")?;
        }
    }
    uri.push_str("?mode=ro&immutable=1");
    if rusqlite::version_number() < 3_054_001 {
        return Err("SQLite 3.54.1 or newer required before opening databases".into());
    }
    let db = Connection::open_with_flags(
        uri,
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    harden(db)
}
fn harden(mut db: Connection) -> R<Connection> {
    db.set_db_config(rusqlite::config::DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    db.execute_batch("PRAGMA trusted_schema=OFF;PRAGMA query_only=ON;PRAGMA temp_store=MEMORY;")?;
    db.set_limit(Limit::SQLITE_LIMIT_LENGTH, 256 * 1024)?;
    let now = Instant::now();
    db.progress_handler(
        10_000,
        Some(move || now.elapsed() > Duration::from_secs(45)),
    )?;
    Ok(db)
}
fn integer(db: &Connection, sql: &str) -> R<i64> {
    Ok(db.query_row(sql, [], |r| r.get(0))?)
}
fn ordinary(db: &Connection, name: &str) -> R<()> {
    let (typ, definition): (String, String) = db.query_row(
        "SELECT type,sql FROM sqlite_schema WHERE name=?1",
        [name],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if typ != "table"
        || !definition
            .trim_start()
            .to_ascii_uppercase()
            .starts_with("CREATE TABLE ")
    {
        return Err("expected ordinary catalog tables, not views or virtual tables".into());
    }
    Ok(())
}
struct Partial(PathBuf);
impl Drop for Partial {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn create_work(root: &Path) -> R<Partial> {
    for n in 0..128 {
        let p = root.join(format!(".room-{}-{n}.partial", std::process::id()));
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        match opts.open(&p) {
            Ok(_) => return Ok(Partial(p)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err("cannot allocate a new private catalog staging file".into())
}
pub fn import(lib: &Library, name: &str, path: &Path) -> R<usize> {
    let start = offline(path)?;
    let source = read_only(path)?;
    import_connection(lib, name, source, || unchanged(path, &start))
}
fn unchanged(path: &Path, start: &fs::Metadata) -> R<()> {
    let end = offline(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if (start.dev(), start.ino()) != (end.dev(), end.ino()) {
            return Err("source replaced during import".into());
        }
    }
    if end.len() != start.len() || end.modified()? != start.modified()? {
        return Err("source changed; please use an offline exported snapshot".into());
    }
    Ok(())
}
fn import_connection(
    lib: &Library,
    name: &str,
    source: Connection,
    verify: impl FnOnce() -> R<()>,
) -> R<usize> {
    if !cfg!(unix) {
        return Err("catalog import currently requires an owner-only Unix profile directory; Windows ACL parity is not verified".into());
    }
    let dest = catalog_path(lib.directory(), name)?;
    match fs::symlink_metadata(&dest) {
        Ok(_) => return Err("catalog already exists; choose a new name".into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    source.execute_batch("BEGIN")?;
    if integer(&source, "PRAGMA user_version")? != ROOM_VERSION {
        return Err(
            "unsupported Room schema: only version 69 exported snapshots are accepted".into(),
        );
    }
    ordinary(&source, "room_master_table")?;
    let id: String = source.query_row(
        "SELECT identity_hash FROM room_master_table WHERE id=42",
        [],
        |r| r.get(0),
    )?;
    if id != ROOM_ID {
        return Err("Room schema identity mismatch".into());
    }
    let mut scoped_rows = 0;
    for spec in COPY {
        ordinary(&source, spec.0)?;
        // Bound CTE expansion before any cross-table joins (even for excluded metadata rows).
        scoped_rows += integer(
            &source,
            &format!(
                "SELECT COUNT(*) FROM (SELECT 1 FROM {} NOT INDEXED LIMIT 750001)",
                spec.0
            ),
        )?;
        if scoped_rows > 750_000 {
            return Err("source catalog table row budget exceeded".into());
        }
    }
    let part = create_work(lib.directory())?;
    let mut db = Connection::open_with_flags(
        &part.0,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON; PRAGMA journal_mode=MEMORY;PRAGMA synchronous=FULL;PRAGMA page_size=4096;PRAGMA max_page_count=32768;")?;
    let tx = db.transaction()?;
    tx.pragma_update(None, "application_id", APP_ID)?;
    tx.pragma_update(None, "user_version", OUR_FORMAT)?;
    let mut count = 0usize;
    let mut bytes = 0usize;
    for &Spec(name, cols, query, n) in COPY {
        tx.execute_batch(&format!("CREATE TABLE {name}({cols}) STRICT"))?;
        let placeholders = vec!["?"; n].join(",");
        let mut put = tx.prepare(&format!("INSERT INTO {name} VALUES({placeholders})"))?;
        let mut get = source.prepare(&(String::from(SCOPE) + query))?;
        let mut rows = get.query([])?;
        while let Some(row) = rows.next()? {
            count += 1;
            if count > MAX_ROWS {
                return Err("catalog row budget exceeded".into());
            }
            let mut vs = Vec::with_capacity(n);
            for col in 0..n {
                let int_column = match name {
                    "song" => col == 2 || col == 3,
                    "playlist_song_map" => col == 0 || col == 3,
                    "song_artist_map" | "song_album_map" | "album_artist_map" => col == 2,
                    _ => false,
                };
                let value = match row.get_ref(col)? {
                    ValueRef::Integer(i) if int_column => Value::Integer(i),
                    ValueRef::Null if name == "song" && col == 4 => Value::Null,
                    ValueRef::Text(s) if !int_column && s.len() <= 16 * 1024 && !s.contains(&0) => {
                        bytes += s.len();
                        Value::Text(std::str::from_utf8(s)?.to_string())
                    }
                    _ => return Err("unexpected catalog field type or size".into()),
                };
                if bytes > MAX_BYTES {
                    return Err("catalog metadata budget exceeded".into());
                }
                vs.push(value);
            }
            put.execute(params_from_iter(vs))?;
        }
    }
    verify()?;
    tx.execute_batch("CREATE INDEX playlist_order ON playlist_song_map(playlistId,position,occurrence);CREATE INDEX album_tracks ON song_album_map(albumId,position,songId);")?;
    tx.commit()?;
    db.close().map_err(|(_, e)| e)?;
    File::open(&part.0)?.sync_all()?;
    fs::hard_link(&part.0, &dest)?;
    drop(part);
    #[cfg(unix)]
    File::open(lib.directory())?.sync_all()?;
    Ok(count)
}
fn browse(lib: &Library, name: &str, sql: &str, key: Option<&str>) -> R<()> {
    let p = catalog_path(lib.directory(), name)?;
    offline(&p)?;
    let conn = read_only(&p)?;
    if integer(&conn, "PRAGMA application_id")? != APP_ID
        || integer(&conn, "PRAGMA user_version")? != OUR_FORMAT
    {
        return Err("not a supported Rust catalog".into());
    }
    for spec in COPY {
        ordinary(&conn, spec.0)?;
    }
    let mut stmt = conn.prepare(sql)?;
    let n = stmt.column_count();
    let mut rows = stmt.query(params_from_iter(key))?;
    while let Some(row) = rows.next()? {
        let mut out = Vec::new();
        for i in 0..n {
            out.push(match row.get_ref(i)? {
                ValueRef::Text(x) => serde_json::Value::from(std::str::from_utf8(x)?),
                ValueRef::Integer(x) => x.into(),
                ValueRef::Null => serde_json::Value::Null,
                _ => return Err("invalid catalog value".into()),
            });
        }
        println!("{}", serde_json::to_string(&out)?);
    }
    Ok(())
}
pub fn command(lib: &Library, args: &[OsString]) -> Result<(), String> {
    fn run(lib: &Library, args: &[OsString]) -> R<()> {
        let cmd = args.first().and_then(|s| s.to_str()).unwrap_or("");
        let name = args.get(1).and_then(|s| s.to_str()).unwrap_or("");
        let key = args.get(2).and_then(|s| s.to_str());
        match(cmd,args.len()){
   ("import",3)=>println!("{} records imported into {}",import(lib,name,Path::new(&args[2]))?,name),
   ("import-backup",3)=>println!("{} saved records imported into {}",archive::import_backup(lib,name,Path::new(&args[2]))?,name),
   ("version",1)=>println!("Room source v{ROOM_VERSION}, Rust catalog v{OUR_FORMAT}, SQLite {}",rusqlite::version()),
   ("list",1)=>{let mut names=Vec::new();for f in fs::read_dir(lib.directory())?{let f=f?;if !f.file_type()?.is_file(){continue;}let f=f.file_name();if let Some(n)=f.to_str().and_then(|s|s.strip_prefix("room-")).and_then(|s|s.strip_suffix(".sqlite")){if catalog_path(lib.directory(),n).is_ok(){names.push(n.to_string());}}} names.sort();for n in names{println!("{n}");}},
   ("playlists",2)=>browse(lib,name,"SELECT id,name FROM playlist ORDER BY name,id",None)?,
   ("songs",2)=>browse(lib,name,"SELECT id,title,liked FROM song ORDER BY title,id",None)?,
   ("song-detail",3)=>browse(lib,name,"SELECT id,title,liked,duration,albumHint FROM song WHERE id=?",key)?,
   ("albums",2)=>browse(lib,name,"SELECT id,title FROM album ORDER BY title,id",None)?,
   ("artists",2)=>browse(lib,name,"SELECT id,name FROM artist ORDER BY name,id",None)?,
   ("tracks",3)=>browse(lib,name,"SELECT m.occurrence,m.position,s.id,s.title FROM playlist_song_map m JOIN song s ON s.id=m.songId WHERE m.playlistId=? ORDER BY m.position,m.occurrence",key)?,
   ("album-tracks",3)=>browse(lib,name,"SELECT m.position,s.id,s.title FROM song_album_map m JOIN song s ON s.id=m.songId WHERE m.albumId=? ORDER BY m.position,s.id",key)?,
   ("song-artists",3)=>browse(lib,name,"SELECT m.position,a.id,a.name FROM song_artist_map m JOIN artist a ON a.id=m.artistId WHERE m.songId=? ORDER BY m.position,a.id",key)?,
   ("album-artists",3)=>browse(lib,name,"SELECT m.position,a.id,a.name FROM album_artist_map m JOIN artist a ON a.id=m.artistId WHERE m.albumId=? ORDER BY m.position,a.id",key)?,
   _=>return Err("use: library room import NAME EXPORTED_DB | import-backup NAME EXPORTED_BACKUP | list | songs/artists/albums/playlists NAME | tracks/album-tracks/song-artists/album-artists NAME ID".into())
  }
        Ok(())
    }
    run(lib, args).map_err(|e| format!("catalog: {e}"))
}

#[path = "room_browser.rs"]
pub mod browser;

#[path = "backup_archive.rs"]
mod archive;
