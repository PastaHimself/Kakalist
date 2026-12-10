//! Bounded CSV/TSV tokenizer for the opt-in offline Library. No lookups, filesystem resolution or mapping guesses here.
use crate::playlist;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read},
    path::Path,
};
pub const MAX_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_ROWS: usize = 513;
pub const MAX_COLS: usize = 64;
pub const MAX_CELL: usize = 16384;
fn bad() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid or oversized local CSV/TSV",
    )
}
pub struct Sheet {
    pub rows: Vec<Vec<String>>,
    pub columns: usize,
    pub hash: String,
}
pub fn file(path: &Path) -> io::Result<Sheet> {
    let ext = path.extension().and_then(|s| s.to_str()).ok_or_else(bad)?;
    if !path.is_absolute()
        || !(ext.eq_ignore_ascii_case("csv") || ext.eq_ignore_ascii_case("tsv"))
        || !fs::symlink_metadata(path)?.is_file()
    {
        return Err(bad());
    }
    let mut buf = Vec::new();
    fs::File::open(path)?
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut buf)?;
    if buf.len() > MAX_BYTES {
        return Err(bad());
    }
    let hash = format!("{:x}", Sha256::digest(&buf));
    let text = playlist::decode(buf, MAX_BYTES)?;
    parse(&text, ext.eq_ignore_ascii_case("tsv"), hash)
}
fn detect(text: &str, tabs: bool) -> u8 {
    let delimiters = [b',', b';', b'\t'];
    let mut rows = Vec::new();
    let mut count = [0usize; 3];
    let mut quote = false;
    let mut it = text.bytes().peekable();
    while let Some(c) = it.next() {
        if c == b'"' {
            if quote && it.peek() == Some(&b'"') {
                it.next();
            } else {
                quote = !quote
            }
        } else if !quote {
            if matches!(c, b'\r' | b'\n') {
                if count.iter().any(|x| *x > 0) {
                    rows.push(count);
                    count = [0; 3];
                    if rows.len() == 20 {
                        break;
                    }
                }
                if c == b'\r' && it.peek() == Some(&b'\n') {
                    it.next();
                }
            } else if let Some(i) = delimiters.iter().position(|x| *x == c) {
                count[i] += 1
            }
        }
    }
    if count.iter().any(|x| *x > 0) {
        rows.push(count)
    }
    let mut winner = 0;
    let mut high = (0, false, 0);
    for i in 0..3 {
        let consistency = rows
            .iter()
            .filter(|r| r[i] > 0)
            .map(|r| rows.iter().filter(|s| s[i] == r[i]).count())
            .max()
            .unwrap_or(0);
        let score = (
            consistency,
            tabs && i == 2 && consistency > 0,
            rows.first().map_or(0, |r| r[i]),
        );
        if score > high {
            winner = i;
            high = score
        }
    }
    delimiters[winner]
}
pub fn parse(text: &str, tabs: bool, hash: String) -> io::Result<Sheet> {
    if text.len() > MAX_BYTES * 2 || text.contains('\0') {
        return Err(bad());
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let data = text.as_bytes();
    let (d, text) = if data.len() >= 6
        && data[..4].eq_ignore_ascii_case(b"sep=")
        && matches!(data[4], b',' | b';' | b'\t')
        && matches!(data[5], b'\r' | b'\n')
    {
        (
            data[4],
            &text[if data.get(5..7) == Some(b"\r\n") {
                7
            } else {
                6
            }..],
        )
    } else {
        (detect(text, tabs), text)
    };
    let mut rows = vec![];
    let mut row = vec![];
    let mut cell = String::new();
    let mut quoted = false;
    let mut closed = false;
    let mut columns = 0;
    fn end_cell(row: &mut Vec<String>, cell: &mut String) -> io::Result<()> {
        if row.len() >= MAX_COLS {
            return Err(bad());
        }
        row.push(std::mem::take(cell));
        Ok(())
    }
    fn end_row(
        rows: &mut Vec<Vec<String>>,
        row: &mut Vec<String>,
        columns: &mut usize,
    ) -> io::Result<()> {
        let r = std::mem::take(row);
        if !rows.is_empty() || r.iter().any(|x| !x.trim().is_empty()) {
            if rows.len() >= MAX_ROWS {
                return Err(bad());
            }
            *columns = (*columns).max(r.len());
            rows.push(r)
        }
        Ok(())
    }
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        if quoted {
            if c != '"' {
                cell.push(c)
            } else if it.peek() == Some(&'"') {
                it.next();
                cell.push('"')
            } else {
                quoted = false;
                closed = true
            }
        } else if c == d as char {
            end_cell(&mut row, &mut cell)?;
            closed = false
        } else if c == '\r' || c == '\n' {
            end_cell(&mut row, &mut cell)?;
            end_row(&mut rows, &mut row, &mut columns)?;
            closed = false;
            if c == '\r' && it.peek() == Some(&'\n') {
                it.next();
            }
        } else if c == '"' && cell.is_empty() && !closed {
            quoted = true
        } else if closed || c == '"' {
            return Err(bad());
        } else {
            cell.push(c)
        }
        if cell.len() > MAX_CELL {
            return Err(bad());
        }
    }
    if quoted {
        return Err(bad());
    }
    if !cell.is_empty() || !row.is_empty() || closed {
        end_cell(&mut row, &mut cell)?;
        end_row(&mut rows, &mut row, &mut columns)?
    }
    Ok(Sheet {
        rows,
        columns,
        hash,
    })
}
use crate::{
    playback::{audio_signature, LocalMedia, PathScope},
    playlist::{Playlist, Track},
};
use std::io::Write;
pub fn is_table(p: &Path) -> bool {
    p.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("csv") || s.eq_ignore_ascii_case("tsv"))
}
pub struct Mapping {
    pub header: bool,
    pub path: usize,
    pub title: Option<usize>,
    pub artist: Option<usize>,
    pub album: Option<usize>,
}
pub(crate) fn mapped(path: &Path, hash: &str, m: &Mapping) -> io::Result<Vec<Track>> {
    let s = file(path)?;
    if s.hash != hash {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "source changed since preview",
        ));
    }
    let mut used = [false; MAX_COLS];
    for i in [Some(m.path), m.title, m.artist, m.album]
        .into_iter()
        .flatten()
    {
        if i >= s.columns || std::mem::replace(&mut used[i], true) {
            return Err(bad());
        }
    }
    let scope = LocalMedia::new(path, PathScope::PlaylistDirectory)?;
    let safe = m.header && s.rows.first().is_some_and(|r| is_safe_header(r));
    let mut tracks = vec![];
    for row in s
        .rows
        .iter()
        .skip(usize::from(m.header))
        .filter(|r| r.iter().any(|v| !v.trim().is_empty()))
    {
        if safe && (row.len() != 4 || row.iter().any(|v| !v.starts_with(ESC))) {
            return Err(bad());
        }
        let get = |i: Option<usize>| {
            let raw = i.and_then(|n| row.get(n)).map(String::as_str).unwrap_or("");
            if safe {
                raw.strip_prefix(ESC).unwrap_or(raw)
            } else {
                raw
            }
        };
        let reference = get(Some(m.path));
        if reference.is_empty()
            || reference.contains(['\r', '\n'])
            || !scope
                .resolve(reference)
                .ok()
                .as_deref()
                .is_some_and(audio_signature)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "a mapped media path is missing, outside the playlist, or unsupported",
            ));
        }
        tracks.push(Track::mapped(
            reference.to_string(),
            get(m.title).to_owned(),
            get(m.artist).to_owned(),
            get(m.album).to_owned(),
        ));
    }
    if !(1..=512).contains(&tracks.len()) {
        return Err(bad());
    }
    Ok(tracks)
}
pub(crate) fn write_tracks(ts: &[Track], mut out: impl Write) -> io::Result<()> {
    let mut total = 0;
    for t in ts {
        for s in [t.reference(), t.title(), t.artist(), t.album()] {
            total += s.len() + 4;
            if total > 8 * 1024 * 1024 || s.len() > MAX_CELL {
                return Err(bad());
            }
            out.write_all(&(s.len() as u32).to_be_bytes())?;
            out.write_all(s.as_bytes())?;
        }
    }
    Ok(())
}
pub(crate) fn read_tracks(mut input: impl Read, n: usize) -> io::Result<Playlist> {
    let mut total = 0;
    let mut ts = vec![];
    for _ in 0..n {
        let mut read = || -> io::Result<String> {
            let mut a = [0; 4];
            input.read_exact(&mut a)?;
            let n = u32::from_be_bytes(a) as usize;
            total += n + 4;
            if n > MAX_CELL || total > 8 * 1024 * 1024 {
                return Err(bad());
            }
            let mut b = vec![0; n];
            input.read_exact(&mut b)?;
            let s = String::from_utf8(b).map_err(|_| bad())?;
            if s.contains('\0') {
                return Err(bad());
            }
            Ok(s)
        };
        let p = read()?;
        if p.is_empty() || p.contains(['\r', '\n']) {
            return Err(bad());
        }
        ts.push(Track::mapped(p, read()?, read()?, read()?));
    }
    if input.read(&mut [0; 1])? != 0 {
        return Err(bad());
    }
    Ok(Playlist::mapped(ts))
}
// Every data cell is prefixed, even if it looks harmless. Keep the prefix as text in spreadsheet programs.
// Decode only within this marked dialect; ordinary third-party CSV is always literal.
const ESC: &str = "text:";
const SAFE_HEADERS: [&str; 4] = [
    "path [Kakalist text v1]",
    "title [Kakalist text v1]",
    "artist [Kakalist text v1]",
    "album [Kakalist text v1]",
];
pub fn is_safe_header(row: &[String]) -> bool {
    row.iter().map(String::as_str).eq(SAFE_HEADERS)
}
pub fn safe_mapping() -> Mapping {
    Mapping {
        header: true,
        path: 0,
        title: Some(1),
        artist: Some(2),
        album: Some(3),
    }
}
/// Never overwrites; hard-link publication exposes only a fully synced file. Unsupported filesystems fail closed.
pub fn export_safe_csv(lib: &crate::library::Library, id: &str, dest: &Path) -> io::Result<()> {
    use std::fs::OpenOptions;
    use std::io::BufWriter;
    use std::sync::atomic::{AtomicU64, Ordering};
    let (entry, list) = lib.load(id)?;
    if !dest.is_absolute()
        || dest
            .extension()
            .and_then(|e| e.to_str())
            .is_none_or(|e| !e.eq_ignore_ascii_case("csv"))
    {
        return Err(bad());
    }
    let dir = dest.parent().ok_or_else(bad)?.canonicalize()?;
    if entry.source.parent().ok_or_else(bad)?.canonicalize()? != dir {
        return Err(io::Error::other(
            "export beside the original playlist to preserve relative media paths",
        ));
    }
    if !(1..=512).contains(&entry.tracks) {
        return Err(bad());
    }
    let scope = LocalMedia::new(&entry.source, PathScope::PlaylistDirectory)?;
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let (temp, file) = loop {
        let t = dir.join(format!(
            ".kakalist-export-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut op = OpenOptions::new();
        op.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            op.mode(0o600);
        }
        match op.open(&t) {
            Ok(f) => break (t, f),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    struct Guard(std::path::PathBuf);
    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }
    let _g = Guard(temp.clone());
    let mut out = BufWriter::new(file);
    let header = SAFE_HEADERS.join(",") + "\r\n";
    out.write_all(header.as_bytes())?;
    let mut total = header.len();
    for t in list.tracks() {
        if !scope
            .resolve(t.reference())
            .ok()
            .as_deref()
            .is_some_and(audio_signature)
        {
            return Err(io::Error::other("missing or unsupported local media"));
        }
        for (i, s) in [t.reference(), t.title(), t.artist(), t.album()]
            .into_iter()
            .enumerate()
        {
            if s.len() + ESC.len() > MAX_CELL {
                return Err(bad());
            }
            let b = s.as_bytes();
            let n = ESC.len()
                + b.len()
                + b.iter().filter(|c| **c == b'"').count()
                + 2
                + if i == 3 { 2 } else { 1 };
            total += n;
            if total > MAX_BYTES {
                return Err(bad());
            }
            out.write_all(b"\"text:")?;
            for chunk in s.split_inclusive('"') {
                out.write_all(chunk.as_bytes())?;
                if chunk.ends_with('"') {
                    out.write_all(b"\"")?;
                }
            }
            out.write_all(if i == 3 { b"\"\r\n" } else { b"\"," })?;
        }
    }
    out.flush()?;
    out.get_ref().sync_all()?;
    drop(out);
    fs::hard_link(&temp, dest)?;
    #[cfg(unix)]
    fs::File::open(&dir)?.sync_all()?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_csv_matches_original_delimiter_and_quotes() {
        for d in [",", ";", "\t"] {
            let text = format!("sep={d}\r\n\r\nA{d}B\r\n\"☃{d}\"\"one\r\ntwo\"{d}path\r\n");
            let s = parse(&text, false, String::new()).unwrap();
            assert_eq!(s.columns, 2);
            assert_eq!(s.rows[1], [format!("☃{d}\"one\r\ntwo"), "path".into()]);
        }
        for bad in ["a,\"unterminated", "\"x\"whitespace,y", "x\"y,z", "a\0,b"] {
            assert!(parse(bad, false, String::new()).is_err())
        }
        assert_eq!(detect("a,b\tc\nd,e\tf", true), b'\t');
        assert_eq!(detect("a,b\tc\nd,e\tf", false), b',');
    }
}

#[cfg(test)]
mod snapshot_tests {
    use super::*;
    use crate::library::Library;
    #[test]
    fn unicode_byte_orders_selected_fields_stale_and_archive_deck() {
        let tmp = std::env::temp_dir().join(format!("kakalist-tables-{}", std::process::id()));
        std::fs::create_dir(&tmp).unwrap();
        struct Guard(std::path::PathBuf);
        impl Drop for Guard {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _g = Guard(tmp.clone());
        let lib = Library::open(tmp.join("private")).unwrap();
        let src = tmp.join("音.csv");
        std::fs::write(tmp.join("a.wav"), b"RIFF0000WAVE").unwrap();
        let txt="sep=;\r\nPath;Title;Artist;Album;Unused\r\na.wav;\"é;音\r\n\"\"wolf\"\"\";☃;Album;IGNORED-SECRET\r\na.wav;Beta;☃;Album2;x\r\n";
        let map = || Mapping {
            header: true,
            path: 0,
            title: Some(1),
            artist: Some(2),
            album: Some(3),
        };
        for bytes in [
            [b"\xef\xbb\xbf".to_vec(), txt.as_bytes().to_vec()].concat(),
            [
                b"\xfe\xff".to_vec(),
                txt.encode_utf16().flat_map(u16::to_be_bytes).collect(),
            ]
            .concat(),
            [
                b"\xff\xfe".to_vec(),
                txt.encode_utf16().flat_map(u16::to_le_bytes).collect(),
            ]
            .concat(),
        ] {
            std::fs::write(&src, &bytes).unwrap();
            let sheet = file(&src).unwrap();
            let saved = lib.import_table(&src, &sheet.hash, map()).unwrap();
            let id = saved.entry.id;
            let (_, p) = lib.load(&id).unwrap();
            assert_eq!(p.tracks()[0].title(), "é;音\r\n\"wolf\"");
            assert_eq!(p.tracks()[1].album(), "Album2");
            assert_eq!(p.tracks()[0].reference(), p.tracks()[1].reference());
            let mut export = Vec::new();
            assert!(p.write(&mut export).is_err());
            assert!(export.is_empty());
            let mut hash = Vec::new();
            p.identity(&mut hash).unwrap();
            assert!(!String::from_utf8_lossy(&hash).contains("IGNORED-SECRET"));
            let snapshot = tmp.join("private").join(format!("{id}.kkl"));
            let before = std::fs::read(&snapshot).unwrap();
            assert_eq!(std::fs::read(&src).unwrap(), bytes);
            assert!(!String::from_utf8_lossy(&before).contains("IGNORED-SECRET"));
            let mut duplicate = map();
            duplicate.title = Some(0);
            assert!(lib.import_table(&src, &sheet.hash, duplicate).is_err());
            assert!(lib.import(&src).is_err());
            assert_eq!(std::fs::read(&snapshot).unwrap(), before);
            lib.archive(&id).unwrap();
            assert!(lib.import_table(&src, &sheet.hash, map()).is_err());
            lib.restore_archived(&id).unwrap();
            assert_eq!(std::fs::read(snapshot).unwrap(), before);
        }
    }
}
