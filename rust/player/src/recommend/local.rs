//! Single-worker contract: enqueue off the UI thread, retain only the latest request.
//! Cache only in memory and discard on profile/rights/catalog revision; no global singleton.
use super::{similarity, Invalid, Mode, Shelf, Track, MAX_CANDIDATES, MAX_RESULTS, MAX_SEEDS};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Default)]
pub struct Generation(AtomicU64);
impl Generation {
    /// Advance on opt-out, profile switch, data change, or a new request.
    pub fn invalidate(&self) -> u64 {
        self.0.fetch_add(1, Ordering::AcqRel).wrapping_add(1)
    }
    pub fn current(&self, ticket: u64) -> bool {
        self.0.load(Ordering::Acquire) == ticket
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Canceled,
    Invalid(Invalid),
}

/// When writing back to UI, re-check generation on its owning event loop.
/// No global cache: use at most one result for the same ticket and exact caller inputs.
pub fn compute(
    catalog: &[Track],
    seeds: &[u32],
    excluded: &[u32],
    limit: usize,
    generation: &Generation,
    ticket: u64,
) -> Result<Shelf, Error> {
    let check = || {
        if generation.current(ticket) {
            Ok(())
        } else {
            Err(Error::Canceled)
        }
    };
    check()?;
    if catalog.len() > MAX_CANDIDATES || excluded.len() > MAX_CANDIDATES || seeds.len() > MAX_SEEDS
    {
        return Err(Error::Invalid(Invalid::TooLarge));
    }
    if limit == 0 || limit > MAX_RESULTS {
        return Err(Error::Invalid(Invalid::InvalidLimit));
    }
    let mut deny = HashSet::with_capacity(excluded.len());
    for (i, &id) in excluded.iter().enumerate() {
        if i % 64 == 0 {
            check()?
        };
        deny.insert(id);
    }
    let seed_ids: HashSet<_> = seeds.iter().copied().collect();
    let mut profiles = Vec::with_capacity(seed_ids.len());
    let mut seen = HashSet::with_capacity(catalog.len());
    for (i, t) in catalog.iter().enumerate() {
        if i % 64 == 0 {
            check()?
        }
        if !seen.insert(t.id) {
            return Err(Error::Invalid(Invalid::DuplicateId));
        }
        if seed_ids.contains(&t.id) && !deny.contains(&t.id) && (t.tags != 0 || t.artist != 0) {
            profiles.push(t);
        }
    }
    let mut heap = BinaryHeap::with_capacity(limit + 1);
    for (i, t) in catalog.iter().enumerate() {
        if i % 64 == 0 {
            check()?
        }
        if deny.contains(&t.id) || seed_ids.contains(&t.id) {
            continue;
        }
        let best = profiles
            .iter()
            .map(|s| {
                similarity(s.tags, t.tags) + 220 * i32::from(s.artist != 0 && s.artist == t.artist)
            })
            .max()
            .unwrap_or(0);
        let key = (
            Reverse(best),
            Reverse(t.popularity),
            Reverse(t.released),
            t.id,
        );
        if heap.len() < limit {
            heap.push(key)
        } else if heap.peek().is_some_and(|worst| key < *worst) {
            heap.pop();
            heap.push(key);
        }
    }
    check()?;
    Ok(Shelf {
        mode: if profiles.is_empty() {
            Mode::ColdStart
        } else {
            Mode::Personal
        },
        ids: heap.into_sorted_vec().into_iter().map(|r| r.3).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(id: u32, artist: u32, tags: u64) -> Track {
        Track {
            id,
            artist,
            tags,
            popularity: id as u16,
            released: id,
        }
    }
    #[test]
    fn semantic_controls() {
        let g = Generation::default();
        let ticket = g.invalidate();
        let c = [
            row(1, 2, 1),
            row(2, 2, 0),
            row(3, 3, 1),
            row(4, 4, 0),
            row(5, 2, 1),
        ];
        assert_eq!(
            compute(&c, &[1, 1], &[5], 4, &g, ticket).unwrap().ids,
            [3, 2, 4]
        );
        assert_eq!(
            compute(&c, &[1], &[1], 2, &g, ticket).unwrap().mode,
            Mode::ColdStart
        );
        assert!(compute(&[], &[], &[], 10, &g, ticket)
            .unwrap()
            .ids
            .is_empty());
        assert_eq!(
            compute(&[c[0], c[0]], &[], &[], 1, &g, ticket),
            Err(Error::Invalid(Invalid::DuplicateId))
        );
        g.invalidate();
        assert_eq!(compute(&c, &[], &[], 2, &g, ticket), Err(Error::Canceled));
    }
    #[test]
    fn cold_start_stable_tiebreaks_and_limits() {
        let g = Generation::default();
        let tick = g.invalidate();
        let same = |id| Track {
            id,
            artist: 0,
            tags: 0,
            popularity: 7,
            released: 11,
        };
        let c = [same(3), same(2), same(1)];
        let r = compute(&c, &[88], &[3, 3], 2, &g, tick).unwrap();
        assert_eq!(
            r,
            Shelf {
                mode: Mode::ColdStart,
                ids: vec![1, 2]
            }
        );
        assert_eq!(
            compute(&[c[2], c[1], c[0]], &[], &[3], 2, &g, tick).unwrap(),
            r
        );
        assert!(compute(&c, &[], &[1, 2, 3], 2, &g, tick)
            .unwrap()
            .ids
            .is_empty());
        assert_eq!(
            compute(&vec![same(1); MAX_CANDIDATES + 1], &[], &[], 2, &g, tick),
            Err(Error::Invalid(Invalid::TooLarge))
        );
        assert_eq!(
            compute(&c, &[], &[], 0, &g, tick),
            Err(Error::Invalid(Invalid::InvalidLimit))
        );
    }
}
