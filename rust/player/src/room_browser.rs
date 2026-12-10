//! The desktop browser can only list immutable sanitized catalogs or query fixed projections.
use super::{catalog_path, integer, offline, ordinary, read_only, Library, APP_ID, OUR_FORMAT, R};
use rusqlite::{params_from_iter, types::Value};
use serde_json::{json, Value as Json};
use std::{
    fs,
    io::{Read, Write},
};

const MAX_IN: u64 = 32 * 1024;
const MAX_OUT: usize = 3 * 1024 * 1024;
pub fn bridge(lib: &Library, input: impl Read, mut output: impl Write) -> R<()> {
    let mut bytes = Vec::new();
    input.take(MAX_IN + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_IN {
        return Err("catalog request too large".into());
    }
    let request: Json = serde_json::from_slice(&bytes)?;
    let obj = request.as_object().ok_or("invalid catalog request")?;
    if obj.len() != 6 || obj.get("v").and_then(Json::as_i64) != Some(1) {
        return Err("unknown catalog request version".into());
    }
    let strval = |k: &str| {
        obj.get(k)
            .and_then(Json::as_str)
            .filter(|v| v.len() <= 16 * 1024 && !v.contains('\0'))
            .ok_or("invalid catalog selector")
    };
    let kind = strval("kind")?;
    let name = strval("catalog")?;
    let id = strval("id")?;
    let offset = obj
        .get("offset")
        .and_then(Json::as_u64)
        .filter(|n| *n <= 250_000)
        .ok_or("invalid page offset")? as usize;
    let limit = obj
        .get("limit")
        .and_then(Json::as_u64)
        .filter(|n| (1..=64).contains(n))
        .ok_or("limit must be 1–64")? as usize;
    let mut out = Vec::new();
    if kind == "catalogs" {
        if !name.is_empty() || !id.is_empty() {
            return Err("unexpected catalog selectors".into());
        }
        let mut names = Vec::new();
        for f in fs::read_dir(lib.directory())? {
            let f = f?;
            if !f.file_type()?.is_file() {
                continue;
            }
            let file = f.file_name();
            if let Some(n) = file
                .to_str()
                .and_then(|v| v.strip_prefix("room-"))
                .and_then(|v| v.strip_suffix(".sqlite"))
            {
                if catalog_path(lib.directory(), n).is_ok() {
                    if names.len() >= 10_000 {
                        return Err("too many catalogs".into());
                    }
                    names.push(n.to_string());
                }
            }
        }
        names.sort();
        for n in names.into_iter().skip(offset).take(limit + 1) {
            out.push(json!([n, n, n, ""]));
        }
    } else {
        let (sql,filter)=match kind{
   "playlists"=>("SELECT id,id,name,'' FROM playlist ORDER BY name,id",false),
   "songs"=>("SELECT id,id,title,CAST(duration AS TEXT) FROM song ORDER BY title,id",false),
   "artists"=>("SELECT id,id,name,'' FROM artist ORDER BY name,id",false),
   "albums"=>("SELECT id,id,title,'' FROM album ORDER BY title,id",false),
   "tracks"=>("SELECT CAST(m.occurrence AS TEXT),s.id,s.title,CAST(m.position AS TEXT) FROM playlist_song_map m JOIN song s ON s.id=m.songId WHERE m.playlistId=? ORDER BY m.position,m.occurrence",true),
   "album-tracks"=>("SELECT s.id,s.id,s.title,CAST(m.position AS TEXT) FROM song_album_map m JOIN song s ON s.id=m.songId WHERE m.albumId=? ORDER BY m.position,s.id",true),
   "song-artists"=>("SELECT a.id,a.id,a.name,CAST(m.position AS TEXT) FROM song_artist_map m JOIN artist a ON a.id=m.artistId WHERE m.songId=? ORDER BY m.position,a.id",true),
   "artist-songs"=>("SELECT s.id,s.id,s.title,CAST(s.duration AS TEXT) FROM song_artist_map m JOIN song s ON s.id=m.songId WHERE m.artistId=? ORDER BY s.title,s.id",true),
   _=>return Err("unknown read-only view".into())
  };
        if filter == id.is_empty() {
            return Err("unexpected parent selector".into());
        }
        let p = catalog_path(lib.directory(), name)?;
        offline(&p)?;
        let db = read_only(&p)?;
        if integer(&db, "PRAGMA application_id")? != APP_ID
            || integer(&db, "PRAGMA user_version")? != OUR_FORMAT
        {
            return Err("not a supported Rust catalog".into());
        }
        for t in super::COPY {
            ordinary(&db, t.0)?;
        }
        let mut params = Vec::new();
        if filter {
            params.push(Value::Text(id.to_string()));
        }
        params.push(Value::Integer((limit + 1) as i64));
        params.push(Value::Integer(offset as i64));
        let mut stmt = db.prepare(&(String::from(sql) + " LIMIT ? OFFSET ?"))?;
        let mut rows = stmt.query(params_from_iter(params))?;
        let mut size = 0;
        while let Some(r) = rows.next()? {
            let mut fields = Vec::new();
            for i in 0..4 {
                let field = r.get_ref(i)?.as_str()?;
                size += field.len();
                if size > MAX_OUT || field.len() > 16 * 1024 {
                    return Err("catalog reply too large".into());
                }
                fields.push(field);
            }
            out.push(json!(fields));
        }
    }
    let more = out.len() > limit;
    out.truncate(limit);
    let reply = serde_json::to_vec(&json!({"v":1,"more":more,"rows":out}))?;
    if reply.len() > MAX_OUT {
        return Err("catalog reply too large".into());
    }
    output.write_all(&reply)?;
    Ok(())
}
