//! FCast-v3 numeric control/status decisions. No sockets, credentials, URLs, or unbounded bodies.
pub const MAX: i32 = 32000;
/// Four FCast little-endian bytes represented as one BIG-endian JVM writeInt word.
pub fn header(body: i32) -> Option<i32> {
    if !(0..MAX).contains(&body) {
        return None;
    }
    Some(i32::from_be_bytes((1 + body).to_le_bytes()))
}
pub fn size(word: i32) -> Option<i32> {
    let n = i32::from_le_bytes(word.to_be_bytes());
    (1..=MAX).contains(&n).then_some(n)
}
/// 1=resume existing, 2=reload stopped media; 3=send seek; 4=queue seek for replay.
pub fn command(op: i32, flags: i32) -> Option<i32> {
    if !(0..8).contains(&flags) {
        return None;
    }
    let stopped = flags & 3 != 0;
    match op {
        1 => Some(if stopped && flags & 4 != 0 { 2 } else { 1 }),
        2 => Some(if stopped { 4 } else { 3 }),
        _ => None,
    }
}
/// Result flags: accept, ended, reset replay position. Even an ignored near-end report preserves Kotlin's original reset.
pub fn status(
    flags: i32,
    expected_duration: i64,
    duration: i64,
    expected_start: i64,
    position: i64,
) -> Option<i32> {
    if !(0..32).contains(&flags)
        || [expected_duration, duration, expected_start, position]
            .iter()
            .any(|x| *x < 0)
    {
        return None;
    }
    let was = flags & 1 != 0;
    let idle = flags & 2 != 0;
    let ended_before = flags & 4 != 0;
    let waiting = flags & 8 != 0;
    let has_pos = flags & 16 != 0;
    let ended = ended_before || (was && idle && duration > 0 && position >= duration - 1500);
    let accept = !waiting
        || (!ended
            && has_pos
            && expected_start.abs_diff(position) <= 5000
            && (expected_duration == 0
                || duration == 0
                || expected_duration.abs_diff(duration) <= 1500));
    Some(i32::from(accept) | (i32::from(ended) * 2) | (i32::from(ended && !ended_before) * 4))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn framing_commands() {
        for n in [0, 1, 13, 31999] {
            assert_eq!(size(header(n).unwrap()), Some(n + 1));
        }
        assert!(header(32000).is_none());
        assert!(size(0).is_none());
        assert_eq!(command(1, 5), Some(2));
        assert_eq!(command(2, 2), Some(4));
    }
    #[test]
    fn replacement_and_eof() {
        assert_eq!(status(24, 60000, 60000, 0, 5001), Some(0));
        assert_eq!(status(24, 60000, 60000, 0, 5000), Some(1));
        assert_eq!(status(19, 60000, 60000, 0, 58500), Some(7));
        assert_eq!(status(7, 60000, 60000, 0, 58500), Some(3));
    }
}
