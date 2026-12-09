//! Provider page and cursor decisions. No account, HTTP, metadata, URLs or cursor values enter here.
use std::{
    collections::HashSet,
    io::{self, Read, Write},
};
pub const MAX_ROWS: usize = 100_000;
const CAP: usize = 8 * 1024 * 1024;
const REQUEST: &[u8; 8] = b"KKSRQ1\r\n";
const RESPONSE: &[u8; 8] = b"KKSRR1\r\n";
#[derive(Debug, PartialEq, Eq)]
pub struct Selection {
    pub positions: Vec<u32>,
    pub keep_next: bool,
}
pub fn select<'a>(
    rows: impl IntoIterator<Item = (&'a str, bool)>,
    episode_only: bool,
    has_next: bool,
    already_used: bool,
) -> Selection {
    let mut seen = HashSet::new();
    let mut positions = Vec::new();
    for (i, (id, eligible)) in rows.into_iter().enumerate() {
        // Pre-existing desktop policy: first ID wins *before* episode filtering.
        if seen.insert(id) && (!episode_only || eligible) {
            positions.push(i as u32);
        }
    }
    Selection {
        positions,
        keep_next: has_next && !already_used,
    }
}
fn bad() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid search planner v1 frame",
    )
}
pub fn protocol(input: impl Read, mut out: impl Write) -> io::Result<()> {
    fn take<'a>(p: &mut &'a [u8], n: usize) -> io::Result<&'a [u8]> {
        let (a, b) = p.split_at_checked(n).ok_or_else(bad)?;
        *p = b;
        Ok(a)
    }
    fn word(p: &mut &[u8]) -> io::Result<usize> {
        Ok(u32::from_be_bytes(take(p, 4)?.try_into().unwrap()) as usize)
    }
    let mut bytes = Vec::new();
    input.take(CAP as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > CAP {
        return Err(bad());
    }
    let mut p = bytes.as_slice();
    if take(&mut p, 8)? != REQUEST {
        return Err(bad());
    }
    let flags = take(&mut p, 1)?[0];
    if flags > 7 {
        return Err(bad());
    }
    let count = word(&mut p)?;
    if count > MAX_ROWS {
        return Err(bad());
    }
    let mut rows = Vec::with_capacity(count);
    for _ in 0..count {
        let len = word(&mut p)?;
        if len > 4096 {
            return Err(bad());
        }
        let id = std::str::from_utf8(take(&mut p, len)?).map_err(|_| bad())?;
        let flag = take(&mut p, 1)?[0];
        if flag > 1 {
            return Err(bad());
        }
        rows.push((id, flag == 1));
    }
    if !p.is_empty() {
        return Err(bad());
    }
    let plan = select(rows, flags & 1 != 0, flags & 2 != 0, flags & 4 != 0);
    out.write_all(RESPONSE)?;
    out.write_all(&[u8::from(plan.keep_next)])?;
    out.write_all(&(plan.positions.len() as u32).to_be_bytes())?;
    for i in plan.positions {
        out.write_all(&i.to_be_bytes())?;
    }
    out.flush()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn first_id_wins_before_episode_filter() {
        let p = select(
            [
                ("one", false),
                ("two", true),
                ("one", true),
                ("three", true),
                ("two", true),
            ],
            true,
            true,
            true,
        );
        assert_eq!(
            p,
            Selection {
                positions: vec![1, 3],
                keep_next: false
            }
        );
    }
    #[test]
    fn mixed_categories_and_cursor_are_preserved() {
        for (next, used, want) in [
            (false, false, false),
            (true, false, true),
            (true, true, false),
        ] {
            let p = select(
                [
                    ("", false),
                    ("album", false),
                    ("song", false),
                    ("album", true),
                ],
                false,
                next,
                used,
            );
            assert_eq!(
                p,
                Selection {
                    positions: vec![0, 1, 2],
                    keep_next: want
                }
            );
        }
    }
    #[test]
    fn malformed_frames_have_no_output() {
        for b in [
            b"nonsense".as_slice(),
            b"KKSRQ1\r\n\x08\0\0\0\0",
            b"KKSRQ1\r\n\0\0\0\0\0trailing",
        ] {
            let mut out = vec![];
            assert!(protocol(b, &mut out).is_err());
            assert!(out.is_empty());
        }
    }
}
