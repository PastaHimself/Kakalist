//! Bounded byte-in/byte-out v1 used by platform FFIs.
use crate::{playlist::Playlist, wire::write_playlist};
use std::io::{self, Write};
pub const INPUT: usize = 4 * 1024 * 1024;
pub const OUTPUT: usize = 8 * 1024 * 1024;
struct Reply(Vec<u8>);
impl Write for Reply {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        if b.len() > OUTPUT.saturating_sub(self.0.len()) {
            return Err(io::Error::other("reply exceeds native limit"));
        }
        self.0.extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
#[derive(Debug)]
pub enum ParseError {
    Limit,
    Invalid,
}
pub fn parse(src: &[u8]) -> Result<Vec<u8>, ParseError> {
    if src.len() > INPUT {
        return Err(ParseError::Limit);
    }
    let list = Playlist::read(src).map_err(|_| ParseError::Invalid)?;
    let mut reply = Reply(vec![]);
    write_playlist(&mut reply, &list).map_err(|_| ParseError::Limit)?;
    Ok(reply.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_reply_writer_preserves_existing_data_on_error() {
        let mut b = Reply(vec![0; OUTPUT]);
        assert!(b.write_all(&[1]).is_err());
        assert_eq!(b.0.len(), OUTPUT);
    }
}
