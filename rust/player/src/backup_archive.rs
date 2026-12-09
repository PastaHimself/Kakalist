//! Narrow read-only projection of official format-2 app exports; no settings extractor.
use super::{harden, import_connection, offline, unchanged, Library, R, ROOM_VERSION};
use rusqlite::Connection;
use serde::Deserialize;
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};
use zip::{CompressionMethod, ZipArchive};

const MIB: u64 = 1024 * 1024;
const DATABASE: u64 = 128 * MIB;
const SETTINGS: u64 = 10 * MIB;
const MANIFEST: u64 = 64 * 1024;
const ARCHIVE: u64 = DATABASE + SETTINGS + MIB;
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Manifest {
    #[serde(default = "v2")]
    format_version: u32,
    platform: String,
    database_version: i64,
}
fn v2() -> u32 {
    2
}

/// Author-produced ZIPs use a normal single-volume EOCD with no comment. Bound metadata before
/// handing an archive to a general ZIP reader: no ZIP64, prefixes or multi-disk archives.
fn central(f: &mut File, size: u64) -> R<u64> {
    if !(22..=ARCHIVE).contains(&size) {
        return Err("unsupported archive size".into());
    }
    let mut head = [0; 4];
    f.read_exact(&mut head)?;
    if head != *b"PK\x03\x04" {
        return Err("not a regular app ZIP".into());
    }
    f.seek(SeekFrom::End(-22))?;
    let mut e = [0; 22];
    f.read_exact(&mut e)?;
    let counts = |i| u16::from_le_bytes([e[i], e[i + 1]]);
    if &e[..4] != b"PK\x05\x06"
        || counts(4) != 0
        || counts(6) != 0
        || counts(8) != 3
        || counts(10) != 3
        || counts(20) != 0
    {
        return Err("expected exactly three original backup entries".into());
    }
    let len = u32::from_le_bytes(e[12..16].try_into()?) as u64;
    let off = u32::from_le_bytes(e[16..20].try_into()?) as u64;
    if !(3 * 46..=32 * 1024).contains(&len) || off + len + 22 != size {
        return Err("noncanonical ZIP central directory".into());
    }
    f.rewind()?;
    Ok(off)
}
pub(super) fn import_backup(lib: &Library, name: &str, path: &Path) -> R<usize> {
    if rusqlite::version_number() < 3_054_001 {
        return Err("requires SQLite 3.54.1".into());
    }
    let start = offline(path)?;
    let mut f = File::open(path)?;
    let cd = central(&mut f, start.len())?;
    let mut z = ZipArchive::new(f)?;
    if z.len() != 3 || z.offset() != 0 || z.central_directory_start() != cd {
        return Err("ambiguous ZIP directory".into());
    }
    z.validate_header_consistency()?;
    let mut seen = 0u8;
    for i in 0..z.len() {
        let e = z.by_index_data(i)?;
        let (bit, limit) = match e.name_raw() {
            b"backup.json" => (1, MANIFEST),
            b"song.db" => (2, DATABASE),
            b"settings.json" => (4, SETTINGS),
            _ => return Err("unexpected backup entry".into()),
        };
        if seen & bit != 0
            || !e.is_file()
            || e.is_symlink()
            || e.encrypted()
            || !matches!(
                e.compression(),
                CompressionMethod::Stored | CompressionMethod::Deflated
            )
            || e.size() > limit
            || e.compressed_size() > ARCHIVE
        {
            return Err("unsupported backup member".into());
        }
        seen |= bit;
    }
    if seen != 7 {
        return Err("backup entries missing".into());
    }
    let manifest: Manifest = {
        let mut m = z.by_name("backup.json")?;
        let declared = m.size();
        let mut b = Vec::new();
        (&mut m).take(MANIFEST + 1).read_to_end(&mut b)?;
        if b.len() as u64 != declared || declared == 0 {
            return Err("invalid manifest length".into());
        }
        serde_json::from_slice(&b)?
    };
    if manifest.format_version != 2
        || manifest.database_version != ROOM_VERSION
        || !matches!(manifest.platform.as_str(), "ANDROID" | "DESKTOP" | "IOS")
    {
        return Err("requires original format 2 and Room 69".into());
    }
    // The complete standalone SQLite snapshot exists ONLY in process memory; even private
    // filesystem staging receives only the allowlisted catalog projection. settings.json is
    // never decompressed, parsed or copied, even if it contains selected-account preferences.
    let mut entry = z.by_name("song.db")?;
    let size = entry.size();
    if !(100..=DATABASE).contains(&size) {
        return Err("invalid database length".into());
    }
    let mut head = [0; 100];
    entry.read_exact(&mut head)?;
    if &head[..16] != b"SQLite format 3\0" || head[18] != 1 || head[19] != 1 {
        return Err("requires a closed non-WAL SQLite snapshot".into());
    }
    let mut db = Connection::open_in_memory()?;
    db.deserialize_read_exact(
        "main",
        io::Cursor::new(head).chain(&mut entry),
        usize::try_from(size)?,
        true,
    )?;
    // Force the decoder through EOF/CRC; reject a lying central-directory expanded length.
    if entry.read(&mut [0; 1])? != 0 {
        return Err("database exceeds declared length".into());
    }
    let conn = harden(db)?;
    import_connection(lib, name, conn, || unchanged(path, &start))
}
