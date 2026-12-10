//! Framed desktop ABI v1, also usable by in-process adapters. No media reads or URLs are opened.
use crate::playlist::Playlist;
use std::io::{self, Write};
pub const MAGIC: &[u8; 8] = b"KKM3U\x01\r\n";
/// Network byte order: magic, u32 number of tracks, then per track reference UTF-8
/// string, u8 label presence, and (if present) artist and title UTF-8 strings.
/// Each string starts with its u32 byte length. No sentinel, NUL terminator, or trailing data.
pub fn write_playlist(out: &mut impl Write, list: &Playlist) -> io::Result<()> {
    fn string(out: &mut impl Write, s: &str) -> io::Result<()> {
        let n = u32::try_from(s.len()).map_err(|_| io::Error::other("field length overflow"))?;
        out.write_all(&n.to_be_bytes())?;
        out.write_all(s.as_bytes())
    }
    out.write_all(MAGIC)?;
    out.write_all(&(list.tracks().len() as u32).to_be_bytes())?;
    for t in list.tracks() {
        string(out, t.reference())?;
        out.write_all(&[u8::from(t.has_label())])?;
        if t.has_label() {
            string(out, t.artist())?;
            string(out, t.title())?;
        }
    }
    out.flush()
}
