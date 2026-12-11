//! Numeric snapshot ABI. It carries no strings, provider IDs, tokens, paths, or raw playback log.
//! The caller owns consent and authorization. Numbers are **dense one-request indices**, never
//! media-ID hashes; only the original caller may map positions in the response to eligible songs.
use super::{
    adaptive::{rank, Request, Surface},
    feedback::{self, End, Evidence, Item, Observation, Origin, Recorder, Signal},
    local::Generation,
    Track,
};
pub const MAX_WORDS: usize = 7 + 5 * 256 + 5 * 96 + 352;
pub fn signal_code(s: Signal) -> i32 {
    match s {
        Signal::Like => 1,
        Signal::Dislike => 2,
        Signal::Engaged => 3,
        Signal::Completed => 4,
        Signal::PassiveCompletion => 5,
        Signal::EarlySkip => 6,
    }
}
fn signal(s: i64) -> Option<Signal> {
    Some(match s {
        1 => Signal::Like,
        2 => Signal::Dislike,
        3 => Signal::Engaged,
        4 => Signal::Completed,
        5 => Signal::PassiveCompletion,
        6 => Signal::EarlySkip,
        _ => return None,
    })
}
/// version 1: action 1=like, 2=dislike, 3=playback. Other/malformed/ambiguous = 0.
pub fn classify(action: i32, origin: i32, end: i32, audible_ms: i64, duration_ms: i64) -> i32 {
    let parse = || -> Option<Evidence> {
        Some(match action {
            1 => Evidence::Like,
            2 => Evidence::Dislike,
            3 => Evidence::Playback {
                origin: match origin {
                    1 => Origin::Selected,
                    2 => Origin::Autoplay,
                    _ => Origin::Unknown,
                },
                end: match end {
                    1 => End::Natural,
                    2 => End::UserNext,
                    3 => End::Error,
                    4 => End::Interrupted,
                    _ => return None,
                },
                audible_ms: u32::try_from(audible_ms).ok()?,
                duration_ms: if duration_ms == -1 {
                    None
                } else {
                    Some(u32::try_from(duration_ms).ok()?)
                },
            },
            _ => return None,
        })
    };
    parse()
        .and_then(feedback::classify)
        .map(signal_code)
        .unwrap_or(0)
}
/// Bounded, decoded numeric features for offline comparators. No global mutable state.
pub struct Frame {
    pub now: u64,
    pub surface: Surface,
    pub limit: usize,
    pub tracks: Vec<Track>,
    pub observations: Vec<Observation>,
    pub denied: Vec<u32>,
    pub positions: [Option<i32>; 353],
}
/// Header: [1,now-sec,surface(1–4),limit,ntracks,nfeedback,ndenied].
/// Rows: [track,artist,tags,popularity,release] and [track,artist,tags,signal,time].
/// All rows in event sequence order. Final ndenied words are authoritative local exclusions.
/// Returns indices in the passed candidate array, not IDs. Malformed input fails closed.
pub fn decode(words: &[i64]) -> Option<Frame> {
    if words.len() < 7 || words.len() > MAX_WORDS || words[0] != 1 {
        return None;
    }
    let now = u64::try_from(words[1]).ok()?;
    let surface = match words[2] {
        1 => Surface::Home,
        2 => Surface::Mix,
        3 => Surface::Discovery,
        4 => Surface::Autoplay,
        _ => return None,
    };
    let limit = usize::try_from(words[3]).ok()?;
    if !(1..=20).contains(&limit) {
        return None;
    }
    let c = usize::try_from(words[4]).ok()?;
    let h = usize::try_from(words[5]).ok()?;
    let b = usize::try_from(words[6]).ok()?;
    if c > 256 || h > 96 || b > 352 || words.len() != 7 + 5 * c + 5 * h + b {
        return None;
    }
    // <=256 candidate + <=96 observed distinct track/artist keys; 0 artist means unknown.
    let key = |v: i64, min: i64| {
        if (min..=352).contains(&v) {
            Some(v as u32)
        } else {
            None
        }
    };
    let mut tracks = Vec::with_capacity(c);
    let mut positions = [None; 353];
    for (pos, w) in words[7..7 + 5 * c].chunks_exact(5).enumerate() {
        let id = key(w[0], 1)?;
        if positions[id as usize].replace(pos as i32).is_some() {
            return None;
        }
        tracks.push(Track {
            id,
            artist: key(w[1], 0)?,
            tags: w[2] as u64,
            popularity: u16::try_from(w[3]).ok()?,
            released: u32::try_from(w[4]).ok()?,
        });
    }
    let off = 7 + 5 * c;
    let obs = words[off..off + 5 * h]
        .chunks_exact(5)
        .map(|w| {
            Some(Observation {
                item: Item {
                    track: key(w[0], 1)?,
                    artist: key(w[1], 0)?,
                    tags: w[2] as u64,
                },
                signal: signal(w[3])?,
                at_secs: u64::try_from(w[4]).ok()?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let denied = words[off + 5 * h..]
        .iter()
        .map(|w| key(*w, 1))
        .collect::<Option<Vec<_>>>()?;
    Some(Frame {
        now,
        surface,
        limit,
        tracks,
        observations: obs,
        denied,
        positions,
    })
}
pub fn rank_frame(words: &[i64]) -> Option<Vec<i32>> {
    let Frame {
        now,
        surface,
        limit,
        tracks,
        observations: obs,
        denied,
        positions,
    } = decode(words)?;
    let mut rec = Recorder::default();
    let epoch = rec.reset(true)?;
    if !rec.restore_authorized(epoch, obs) {
        return None;
    }
    let out = rank(
        Request {
            recorder: &rec,
            epoch,
            candidates: &tracks,
            denied: &denied,
            limit,
            surface,
            now_secs: now,
        },
        &Generation::default(),
        0,
    )
    .ok()?;
    out.ids
        .into_iter()
        .map(|id| positions[id as usize])
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_positions_not_provider_ids() {
        let f = [
            1, 10, 1, 2, 2, 1, 0, 88, 9, 0, 9, 0, 64, 8, 0, 1, 0, 35, 8, 0, 1, 9,
        ];
        assert_eq!(rank_frame(&f), Some(vec![1, 0]));
        let mut denied = f.to_vec();
        denied[6] = 1;
        denied.push(64);
        assert_eq!(rank_frame(&denied), Some(vec![0]));
        for i in 0..f.len() {
            assert!(rank_frame(&f[..i]).is_none());
        }
    }
    #[test]
    fn rejects_invalid_lengths_keys_nan_equivalents_and_categorical_errors() {
        assert!(rank_frame(&[1, 0, 1, 10, i64::MAX, 0, 0]).is_none());
        for v in [0, -1, 353, i64::MAX] {
            assert!(rank_frame(&[1, 0, 1, 10, 1, 0, 0, v, 0, -1, 0, 0]).is_none());
        }
        assert!(rank_frame(&[1, 0, 1, 10, 0, 1, 0, 1, 1, 0, 9, 0]).is_none());
        assert_eq!(classify(3, 2, 1, 60000, 60000), 5);
        assert_eq!(classify(3, 1, 1, 60000, 60000), 4);
        for duration in [-2, i64::MAX] {
            assert_eq!(classify(3, 1, 1, 60000, duration), 0);
        }
    }
}
