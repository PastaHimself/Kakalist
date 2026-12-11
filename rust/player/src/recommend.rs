//! Local candidate ranking. The caller supplies permitted catalog rows and explicit seed IDs.
//! No I/O, account identifier, feedback collection, persistent profile, or token is involved.
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_CANDIDATES: usize = 10_000;
pub const MAX_SEEDS: usize = 32;
pub const MAX_RESULTS: usize = 32;

#[derive(Clone, Copy, Debug)]
pub struct Track {
    pub id: u32,
    pub artist: u32,
    /// Artist and track identifiers are local to the supplied catalog. Zero artist means unknown.
    /// Each set bit denotes one caller-defined tag; zero means unknown.
    pub tags: u64,
    pub popularity: u16,
    /// Relative release ordering, not a listening timestamp.
    pub released: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Personal,
    ColdStart,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Shelf {
    pub mode: Mode,
    pub ids: Vec<u32>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invalid {
    TooLarge,
    DuplicateId,
    InvalidLimit,
}
fn similarity(a: u64, b: u64) -> i32 {
    let n = (a | b).count_ones();
    if n == 0 {
        0
    } else {
        (1000 * (a & b).count_ones() / n) as i32
    }
}
/// Blocked, unavailable, and already-played IDs can all be supplied in excluded. They
/// cannot appear in output; excluded seeds never influence ranking. Callers must still
/// enforce playback rights separately. Input order is not a tiebreaker.
pub fn rank(
    catalog: &[Track],
    seed_ids: &[u32],
    excluded: &[u32],
    limit: usize,
) -> Result<Shelf, Invalid> {
    if catalog.len() > MAX_CANDIDATES
        || seed_ids.len() > MAX_SEEDS
        || excluded.len() > MAX_CANDIDATES
    {
        return Err(Invalid::TooLarge);
    }
    if limit == 0 || limit > MAX_RESULTS {
        return Err(Invalid::InvalidLimit);
    }
    let mut ids = BTreeSet::new();
    if catalog.iter().any(|t| !ids.insert(t.id)) {
        return Err(Invalid::DuplicateId);
    }
    let blocked: BTreeSet<_> = excluded.iter().copied().collect();
    let seeds: BTreeSet<_> = seed_ids
        .iter()
        .copied()
        .filter(|i| !blocked.contains(i))
        .collect();
    let seeds: Vec<_> = catalog.iter().filter(|t| seeds.contains(&t.id)).collect();
    let mode = if seeds.iter().all(|s| s.tags == 0 && s.artist == 0) {
        Mode::ColdStart
    } else {
        Mode::Personal
    };
    let mut pool: Vec<_> = catalog
        .iter()
        .filter(|t| !blocked.contains(&t.id) && !seed_ids.contains(&t.id))
        .map(|t| {
            let affinity = seeds
                .iter()
                .map(|s| {
                    similarity(s.tags, t.tags)
                        + i32::from(s.artist != 0 && s.artist == t.artist) * 220
                })
                .max()
                .unwrap_or(0);
            let prior = i32::from(t.popularity) * 100 / i32::from(u16::MAX);
            (t, affinity + prior, 0i32)
        })
        .collect();
    let mut artists = BTreeMap::new();
    let mut out = Vec::with_capacity(limit.min(pool.len()));
    while out.len() < limit {
        let best = pool
            .iter()
            .enumerate()
            .max_by_key(|(_, (t, base, overlap))| {
                let artist_penalty = if t.artist == 0 {
                    0
                } else {
                    artists.get(&t.artist).copied().unwrap_or(0) * 180
                };
                (
                    base - artist_penalty - overlap / 6,
                    t.popularity,
                    t.released,
                    std::cmp::Reverse(t.id),
                )
            })
            .map(|(i, _)| i);
        let Some(i) = best else { break };
        let (t, _, _) = pool.swap_remove(i);
        out.push(t.id);
        if t.artist != 0 {
            *artists.entry(t.artist).or_insert(0) += 1;
        }
        for (next, _, overlap) in &mut pool {
            *overlap = (*overlap).max(similarity(t.tags, next.tags));
        }
    }
    Ok(Shelf { mode, ids: out })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(id: u32, artist: u32, tags: u64, popularity: u16) -> Track {
        Track {
            id,
            artist,
            tags,
            popularity,
            released: id,
        }
    }
    #[test]
    fn no_leakage_and_input_order_invariance() {
        let mut c = vec![
            t(1, 1, 1, 0),
            t(2, 2, 1, 0),
            t(3, 3, 2, 60000),
            t(4, 4, 1, 0),
        ];
        let r = rank(&c, &[1, 1, 3], &[3], 8).unwrap();
        assert_eq!(r.mode, Mode::Personal);
        assert_eq!(r.ids, vec![4, 2]);
        c.reverse();
        assert_eq!(rank(&c, &[1], &[3], 8).unwrap(), r);
        assert_eq!(rank(&c, &[3], &[3], 2).unwrap().mode, Mode::ColdStart);
    }
    #[test]
    fn duplicates_bounds_and_empties_fail_safely() {
        let c = [t(1, 0, 0, 0), t(1, 0, 1, 1)];
        assert_eq!(rank(&c, &[], &[], 2), Err(Invalid::DuplicateId));
        assert_eq!(rank(&[], &[], &[], 0), Err(Invalid::InvalidLimit));
        assert_eq!(rank(&[], &[1; 33], &[], 2), Err(Invalid::TooLarge));
        assert_eq!(
            rank(&[c[0]], &[1], &[], 8).unwrap(),
            Shelf {
                mode: Mode::ColdStart,
                ids: vec![]
            }
        );
    }
}

/// Bounded local-only shelf service for an explicitly opted-in caller.
pub mod local;

/// Local opt-in feedback semantics; not enabled by any playback or UI path.
pub mod feedback;

/// Experimental bounded recommendation ranking; no default application wiring.
pub mod adaptive;

/// Bounded, numeric-only request and result codec.
pub mod wire;

/// Dormant, permission-gated local Discovery candidate composition; no I/O or playback.
pub mod discovery_pool;
