//! M3U subset of UniversalPlaylistParser.kt and CollectionExportFormat.kt.
//! Preserve ordered references and distinguish literal titles from artist/title labels.
use std::io::{self, Read, Write};
use std::path::Path;

pub const MAX_CHARACTERS: usize = 50 * 1024 * 1024;
pub const MAX_TRACKS: usize = 100_000;
const TITLE_ONLY: &str = "#METROLIST:TITLE-ONLY";
const ARTIST_LEN: &str = "#METROLIST:ARTIST-LENGTH:";
const SEP: &str = " - ";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    reference: String,
    title: String,
    artist: String,
    album: String,
    // Preserve fractional EXTINF durations (and unknown "-1") without rounding.
    duration_label: Option<String>,
    has_label: bool,
}
impl Track {
    pub fn reference(&self) -> &str {
        &self.reference
    }
    pub fn title(&self) -> &str {
        &self.title
    }
    pub fn album(&self) -> &str {
        &self.album
    }
    pub fn mapped(reference: String, title: String, artist: String, album: String) -> Self {
        let title = if title.is_empty() {
            reference_title(&reference).to_owned()
        } else {
            title
        };
        Self {
            reference,
            title,
            artist,
            album,
            duration_label: Some("-1".into()),
            has_label: true,
        }
    }
    pub fn artist(&self) -> &str {
        &self.artist
    }
    pub fn has_label(&self) -> bool {
        self.has_label
    }
    pub fn duration_label(&self) -> Option<&str> {
        self.duration_label.as_deref()
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playlist {
    tracks: Vec<Track>,
    mapped: bool,
}
impl Playlist {
    pub(crate) fn mapped(tracks: Vec<Track>) -> Self {
        Self {
            tracks,
            mapped: true,
        }
    }
    pub(crate) fn identity(&self, mut out: impl Write) -> io::Result<()> {
        if !self.mapped {
            return self.write(out);
        }
        out.write_all(b"KKTABLE1")?;
        crate::table::write_tracks(&self.tracks, &mut out)
    }
    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }
    pub fn read(reader: impl Read) -> io::Result<Self> {
        Self::read_limited(reader, MAX_CHARACTERS, MAX_TRACKS)
    }
    fn read_limited(reader: impl Read, max_chars: usize, max_tracks: usize) -> io::Result<Self> {
        let max_bytes = max_chars * 4 + 4;
        let mut bytes = Vec::new();
        reader.take(max_bytes as u64 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > max_bytes {
            return Err(invalid("playlist exceeds size limit"));
        }
        let text = decode(bytes, max_chars)?;
        let mut tracks = Vec::new();
        let mut info = None;
        let mut literal = false;
        let mut next_length = None;
        // Kotlin lineSequence treats CRLF as a single delimiter, including between metadata directives.
        let mut lines = text.split_inclusive(['\r', '\n']).peekable();
        while let Some(raw) = lines.next() {
            if raw.ends_with('\r') && lines.peek() == Some(&"\n") {
                lines.next();
            }
            let artist_length = next_length.take();
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }
            if line
                .get(..8)
                .is_some_and(|p| p.eq_ignore_ascii_case("#EXTINF:"))
            {
                let (duration, label) = line[8..].split_once(',').unwrap_or((&line[8..], ""));
                let label = label.trim();
                let metadata = (!label.is_empty()).then(|| {
                    if literal {
                        ("", label)
                    } else {
                        split_label(label, artist_length)
                    }
                });
                info = Some((duration.trim(), metadata));
                literal = false;
            } else if let Some(length) = line.strip_prefix(ARTIST_LEN) {
                next_length = length
                    .parse::<i32>()
                    .ok()
                    .and_then(|n| usize::try_from(n).ok());
            } else if line == TITLE_ONLY {
                literal = true;
            } else if !line.starts_with('#') {
                if tracks.len() == max_tracks {
                    return Err(invalid("playlist exceeds track limit"));
                }
                if line.contains('\0') {
                    return Err(invalid("NUL in track reference"));
                }
                let (duration, metadata) = info
                    .take()
                    .map(|(d, m)| (Some(d.to_owned()), m))
                    .unwrap_or_default();
                let (artist, title) = metadata.unwrap_or_else(|| ("", reference_title(line)));
                tracks.push(Track {
                    reference: line.to_owned(),
                    album: String::new(),
                    artist: artist.to_owned(),
                    title: title.to_owned(),
                    duration_label: duration,
                    has_label: metadata.is_some(),
                });
                literal = false;
            }
        }
        Ok(Self {
            tracks,
            mapped: false,
        })
    }
    /// Normalize UTF-8 output. Unknown comments and non-track directives are not exported.
    pub fn write(&self, mut out: impl Write) -> io::Result<()> {
        if self.tracks.iter().any(|t| {
            [t.title(), t.artist(), t.reference()]
                .iter()
                .any(|s| s.contains(['\r', '\n', '\0']))
                || !t.album().is_empty()
                || t.reference().starts_with('#')
        }) {
            return Err(invalid(
                "multiline metadata or comment-like path cannot be exported faithfully as M3U",
            ));
        }
        writeln!(out, "#EXTM3U")?;
        for t in &self.tracks {
            if let Some(duration) = &t.duration_label {
                if t.has_label {
                    let matched_artist = !t.artist.is_empty();
                    let label = if matched_artist {
                        format!("{}{}{}", t.artist, SEP, t.title)
                    } else {
                        t.title.clone()
                    };
                    if !matched_artist && split_label(&label, None) != ("", label.as_str()) {
                        writeln!(out, "{TITLE_ONLY}")?;
                    } else if matched_artist
                        && split_label(&label, None) != (t.artist.as_str(), t.title.as_str())
                    {
                        writeln!(out, "{ARTIST_LEN}{}", t.artist.encode_utf16().count())?;
                    }
                    writeln!(out, "#EXTINF:{duration},{label}")?;
                } else {
                    writeln!(out, "#EXTINF:{duration},")?;
                }
            }
            writeln!(out, "{}", t.reference)?;
        }
        Ok(())
    }
    pub fn open(path: &Path) -> io::Result<Self> {
        if !std::fs::metadata(path)?.is_file() {
            return Err(invalid("playlist must be a regular file"));
        }
        Self::read(std::fs::File::open(path)?)
    }
}
fn invalid(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

pub(crate) fn decode(bytes: Vec<u8>, limit: usize) -> io::Result<String> {
    let utf16 = if bytes.starts_with(&[0xFF, 0xFE]) {
        Some((2, true))
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        Some((2, false))
    } else if bytes.len() > 1 && bytes[0] != 0 && bytes[1] == 0 {
        Some((0, true))
    } else if bytes.len() > 1 && bytes[0] == 0 && bytes[1] != 0 {
        Some((0, false))
    } else {
        None
    };
    if let Some((skip, little)) = utf16 {
        let data = &bytes[skip..];
        if data.len() % 2 != 0 || data.len() / 2 > limit {
            return Err(invalid("invalid or oversized UTF-16 playlist"));
        }
        let units = data.chunks_exact(2).map(|p| {
            if little {
                u16::from_le_bytes([p[0], p[1]])
            } else {
                u16::from_be_bytes([p[0], p[1]])
            }
        });
        char::decode_utf16(units)
            .collect::<Result<String, _>>()
            .map_err(|_| invalid("invalid UTF-16 playlist"))
    } else {
        let mut text = String::from_utf8(bytes).map_err(|_| invalid("invalid UTF-8 playlist"))?;
        if text.starts_with('\u{feff}') {
            text.drain(..3);
        }
        if text.encode_utf16().count() > limit {
            return Err(invalid("playlist exceeds size limit"));
        }
        Ok(text)
    }
}
fn reference_title(reference: &str) -> &str {
    let path = reference.split(['?', '#']).next().unwrap_or(reference);
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    if stem.trim().is_empty() {
        reference
    } else {
        stem
    }
}

fn index_utf16(s: &str, units: usize) -> Option<usize> {
    let mut pos = 0;
    for (i, c) in s.char_indices() {
        if pos == units {
            return Some(i);
        }
        pos += c.len_utf16();
        if pos > units {
            return None;
        }
    }
    (pos == units).then_some(s.len())
}
fn unquote(s: &str) -> &str {
    s.trim().trim_matches(['"', '\'', '“', '”'])
}
fn split_label(s: &str, length: Option<usize>) -> (&str, &str) {
    if let Some(i) = length.filter(|n| *n > 0).and_then(|n| index_utf16(s, n)) {
        if let Some(title) = s[i..].strip_prefix(SEP).filter(|v| !v.is_empty()) {
            return (s[..i].trim(), title.trim());
        }
    }
    let split = |sep: &str| {
        s.split_once(sep)
            .filter(|(a, b)| !a.is_empty() && !b.is_empty())
            .map(|(a, b)| (unquote(a), unquote(b)))
    };
    if let Some(pair) = split(SEP) {
        return pair;
    }
    // Mirror the Kotlin/JVM regex: the quoted-title alternative wins over an
    // earlier "by" *inside* its quotes, the bare alternative does not strip
    // quotes, and JVM regex whitespace here is ASCII (not e.g. NBSP).
    let space = |c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c');
    let opening = s.chars().next().filter(|c| matches!(c, '"' | '\'' | '“'));
    let mut bare = None;
    let mut quoted = None;
    if !s.contains(['\u{85}', '\u{2028}', '\u{2029}']) {
        for (i, _) in s.match_indices(['b', 'B']) {
            if !s
                .get(i..i + 2)
                .is_some_and(|v| v.eq_ignore_ascii_case("by"))
            {
                continue;
            }
            let before = &s[..i];
            let after = &s[i + 2..];
            if !before.ends_with(space) || !after.starts_with(space) {
                continue;
            }
            let left = before.trim_end_matches(space);
            let artist = after.trim_start_matches(space);
            if left.is_empty() || artist.is_empty() {
                continue;
            }
            bare.get_or_insert((artist.trim(), left.trim()));
            if let Some(first) = opening {
                if let Some(last) = left
                    .chars()
                    .next_back()
                    .filter(|c| matches!(c, '"' | '\'' | '”'))
                {
                    if first.len_utf8() + last.len_utf8() < left.len() {
                        quoted = Some((
                            artist.trim(),
                            left[first.len_utf8()..left.len() - last.len_utf8()].trim(),
                        ));
                        break;
                    }
                }
            } else {
                break;
            }
        }
    }
    if let Some((artist, title)) = quoted
        .or(bare)
        .filter(|(a, t)| !a.is_empty() && !t.is_empty())
    {
        return (artist, title);
    }
    for sep in [" – ", " — ", " : ", " | "] {
        if let Some(pair) = split(sep) {
            return pair;
        }
    }
    ("", unquote(s))
}
