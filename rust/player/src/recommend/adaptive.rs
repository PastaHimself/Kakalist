//! Experimental worker-only ranker. Consumes an already eligible pool, never retrieves music.
//! Numeric keys here are caller-owned stable profile-local dictionary entries, not lossy hashes.
use super::{
    feedback::{Epoch, Item, Recorder, Signal},
    local::Generation,
    similarity, Track,
};
use std::collections::{BTreeMap, BTreeSet};

pub const POOL: usize = 256;
pub const LIMIT: usize = 20;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Home,
    Mix,
    Discovery,
    Autoplay,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    NoConsent,
    Canceled,
    InvalidInput,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ranked {
    /// False means no usable affinity signal, not that no listening data existed.
    pub personalized: bool,
    pub ids: Vec<u32>,
}
#[derive(Clone, Copy)]
struct Taste {
    item: Item,
    weight: i32,
}
/// All tunables below are candidates for held-out evaluation, not product quality claims.
/// Clock unit is seconds; rollback breaks short-session continuity, future anchors are ignored. A result must be checked
/// again against the current rights/catalog/consent revision on the consuming thread.
pub fn rank(req: Request<'_>, generation: &Generation, ticket: u64) -> Result<Ranked, Failure> {
    let Request {
        recorder,
        epoch,
        candidates,
        denied,
        limit,
        surface,
        now_secs,
    } = req;
    let check = || {
        if generation.current(ticket) {
            Ok(())
        } else {
            Err(Failure::Canceled)
        }
    };
    check()?;
    let events = recorder.observations(epoch).ok_or(Failure::NoConsent)?;
    if candidates.len() > POOL || denied.len() > POOL + 96 || !(1..=LIMIT).contains(&limit) {
        return Err(Failure::InvalidInput);
    }
    let blocked: BTreeSet<_> = denied.iter().copied().collect();
    let mut ids = BTreeSet::new();
    if candidates.iter().any(|c| c.id == 0 || !ids.insert(c.id)) {
        return Err(Failure::InvalidInput);
    }
    let mut seen = BTreeSet::new();
    let mut explicit = BTreeSet::new();
    let mut disliked = BTreeSet::new();
    let mut recent = Vec::with_capacity(3);
    let mut tally: BTreeMap<u32, Taste> = BTreeMap::new();
    let mut session_events = 0;
    let mut right = now_secs;
    let mut active = true;
    for e in events.rev() {
        check()?;
        // Never allow future data to influence earlier predictions, even via recency lists.
        if e.at_secs > now_secs {
            continue;
        }
        // A denied observation must not even bridge two otherwise separate sessions.
        if blocked.contains(&e.item.track) {
            continue;
        }
        active &= right.checked_sub(e.at_secs).is_some_and(|gap| gap <= 1800);
        right = e.at_secs;
        let explicit_vote = matches!(e.signal, Signal::Like | Signal::Dislike);
        if explicit_vote && !explicit.insert(e.item.track) {
            continue;
        }
        if matches!(e.signal, Signal::Dislike) {
            disliked.insert(e.item.track);
        }
        let intentional = matches!(
            e.signal,
            Signal::Completed | Signal::Engaged | Signal::PassiveCompletion
        );
        if intentional {
            seen.insert(e.item.track);
            if recent.len() < 3 && !recent.contains(&e.item.track) {
                recent.push(e.item.track);
            }
        }
        let base = match e.signal {
            Signal::Like => 256,
            Signal::Dislike => -256,
            Signal::Engaged => 48,
            Signal::Completed => 64,
            Signal::PassiveCompletion => 16,
            Signal::EarlySkip => -24,
        };
        let age = (now_secs - e.at_secs) as f64;
        let long = (-(age / (30.0 * 86400.0))).exp2();
        let short = if active && session_events < 20 {
            session_events += 1;
            (-(age / 900.0)).exp2()
        } else {
            0.0
        };
        let blend = if matches!(surface, Surface::Autoplay) {
            0.65
        } else {
            0.25
        };
        let w = (base as f64 * (long + blend * short)).round() as i32;
        let a = tally.entry(e.item.track).or_insert(Taste {
            item: e.item,
            weight: 0,
        });
        a.weight = (a.weight + w).clamp(-512, 512);
    }
    let taste: Vec<_> = tally
        .into_values()
        .filter(|x| x.weight != 0 && (x.item.artist != 0 || x.item.tags != 0))
        .collect();
    let mut scored = Vec::with_capacity(candidates.len());
    let mut has_match = false;
    for (n, c) in candidates.iter().enumerate() {
        if n % 8 == 0 {
            check()?;
        }
        if blocked.contains(&c.id)
            || disliked.contains(&c.id)
            || (surface == Surface::Discovery && seen.contains(&c.id))
            || (surface == Surface::Autoplay && recent.contains(&c.id))
        {
            continue;
        }
        let mut affinity = 0i32;
        for p in &taste {
            let artist = i32::from(c.artist != 0 && p.item.artist == c.artist) * 512;
            let tag = similarity(p.item.tags, c.tags) / 2;
            affinity += ((artist + tag) * p.weight) / 256;
        }
        has_match |= affinity != 0;
        scored.push((
            std::cmp::Reverse(affinity),
            std::cmp::Reverse(c.popularity),
            std::cmp::Reverse(c.released),
            c.id,
        ));
    }
    scored.sort_unstable();
    check()?;
    Ok(Ranked {
        personalized: has_match,
        ids: scored.iter().take(limit).map(|k| k.3).collect(),
    })
}
pub struct Request<'a> {
    pub recorder: &'a Recorder,
    pub epoch: Epoch,
    pub candidates: &'a [Track],
    /// Authoritative blocked/disliked IDs, projected onto this pool plus its bounded history.
    /// A finite evidence ring alone does NOT implement a durable user block or lifetime discovery.
    pub denied: &'a [u32],
    pub limit: usize,
    pub surface: Surface,
    pub now_secs: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recommend::feedback::{End, Evidence, Origin};
    fn track(id: u32, artist: u32, pop: u16) -> Track {
        Track {
            id,
            artist,
            tags: 0,
            popularity: pop,
            released: 1,
        }
    }
    fn item(t: Track) -> Item {
        Item {
            track: t.id,
            artist: t.artist,
            tags: t.tags,
        }
    }
    fn run(
        r: &Recorder,
        e: Epoch,
        c: &[Track],
        deny: &[u32],
        s: Surface,
        now: u64,
    ) -> Result<Ranked, Failure> {
        let g = Generation::default();
        rank(
            Request {
                recorder: r,
                epoch: e,
                candidates: c,
                denied: deny,
                limit: 10,
                surface: s,
                now_secs: now,
            },
            &g,
            0,
        )
    }
    #[test]
    fn cold_stable_then_learns_withheld_items_and_forgets_on_reset() {
        let c = [
            track(1, 1, 1),
            track(2, 1, 2),
            track(3, 3, 7),
            track(4, 4, 0),
        ];
        let mut r = Recorder::default();
        let e = r.reset(true).unwrap();
        let cold = run(&r, e, &c, &[], Surface::Home, 200).unwrap();
        assert_eq!(cold.ids, [3, 2, 1, 4]);
        assert!(!cold.personalized);
        r.record(e, 1, 100, item(c[0]), Evidence::Like);
        assert!(run(&r, e, &c, &[], Surface::Home, 50).unwrap() == cold);
        assert_eq!(
            run(&r, e, &c, &[1], Surface::Home, 200).unwrap().ids,
            [3, 2, 4]
        ); // no seed leakage
        assert_eq!(
            run(&r, e, &c[1..], &[], Surface::Home, 200).unwrap().ids,
            [2, 3, 4]
        );
        let f = r.reset(true).unwrap();
        assert_eq!(
            run(&r, e, &c, &[], Surface::Home, 200),
            Err(Failure::NoConsent)
        );
        assert_eq!(run(&r, f, &c, &[], Surface::Home, 200).unwrap(), cold);
    }
    #[test]
    fn heard_discovery_and_recent_autoplay_and_hard_dislike() {
        let c = [track(1, 1, 9), track(2, 1, 0), track(3, 2, 7)];
        let mut r = Recorder::default();
        let e = r.reset(true).unwrap();
        r.record(
            e,
            1,
            1,
            item(c[0]),
            Evidence::Playback {
                origin: Origin::Selected,
                end: End::Natural,
                audible_ms: 60000,
                duration_ms: Some(60000),
            },
        );
        r.record(e, 2, 2, item(c[2]), Evidence::Dislike);
        for s in [Surface::Discovery, Surface::Autoplay] {
            assert_eq!(run(&r, e, &c, &[], s, 2).unwrap().ids, [2]);
        }
        r.record(e, 3, 2, item(c[2]), Evidence::Like);
        assert!(run(&r, e, &c, &[], Surface::Discovery, 2)
            .unwrap()
            .ids
            .contains(&3));
        assert!(run(&r, e, &c, &[2, 3], Surface::Discovery, 2)
            .unwrap()
            .ids
            .is_empty());
    }
    #[test]
    fn invalid_pool_duplicates_and_cancel_fail_closed() {
        let mut r = Recorder::default();
        let e = r.reset(true).unwrap();
        let t = track(1, 1, 0);
        assert_eq!(
            run(&r, e, &[t, t], &[], Surface::Home, 0),
            Err(Failure::InvalidInput)
        );
        let g = Generation::default();
        g.invalidate();
        assert_eq!(
            rank(
                Request {
                    recorder: &r,
                    epoch: e,
                    candidates: &[t],
                    denied: &[],
                    limit: 1,
                    surface: Surface::Home,
                    now_secs: 0
                },
                &g,
                0
            ),
            Err(Failure::Canceled)
        );
        assert_eq!(
            run(&r, e, &vec![t; POOL + 1], &[], Surface::Home, 0),
            Err(Failure::InvalidInput)
        );
    }
    #[test]
    fn wall_clock_reset_keeps_new_information_and_future_anchors_out() {
        let c = [track(11, 2, 1), track(12, 1, 99)];
        let mut r = Recorder::default();
        let e = r.reset(true).unwrap();
        r.record(e, 1, u64::MAX, item(track(1, 1, 0)), Evidence::Like);
        r.record(e, 2, 300, item(track(2, 2, 0)), Evidence::Like);
        r.record(e, 3, 200, item(track(3, 2, 0)), Evidence::Like);
        assert_eq!(
            run(&r, e, &c, &[], Surface::Home, 400).unwrap().ids,
            [11, 12]
        );
        assert_eq!(
            run(&r, e, &c, &[], Surface::Home, 250).unwrap().ids,
            [11, 12]
        );
    }
    #[test]
    fn denied_observation_cannot_bridge_sessions_or_influence_order() {
        let c = [track(11, 1, 1), track(12, 2, 2)];
        // Three recent passive completions vs. one older active completion: the relative
        // session multiplier decides their order if the denied event bridges the gap.
        let mut a = Recorder::default();
        let ea = a.reset(true).unwrap();
        let mut b = Recorder::default();
        let eb = b.reset(true).unwrap();
        let natural = |origin| Evidence::Playback {
            origin,
            end: End::Natural,
            audible_ms: 60000,
            duration_ms: Some(60000),
        };
        a.record(ea, 1, 10, item(track(1, 1, 0)), natural(Origin::Selected));
        b.record(eb, 1, 10, item(track(1, 1, 0)), natural(Origin::Selected));
        b.record(eb, 2, 1200, item(track(99, 2, 0)), Evidence::Like);
        for i in 0..3 {
            a.record(
                ea,
                3 + i,
                2400,
                item(track(3 + i as u32, 2, 0)),
                natural(Origin::Autoplay),
            );
            b.record(
                eb,
                3 + i,
                2400,
                item(track(3 + i as u32, 2, 0)),
                natural(Origin::Autoplay),
            );
        }
        for now in [2400, 2600, 2800, 3200, 3500, 4000] {
            for s in [
                Surface::Home,
                Surface::Autoplay,
                Surface::Discovery,
                Surface::Mix,
            ] {
                assert_eq!(
                    run(&a, ea, &c, &[99], s, now),
                    run(&b, eb, &c, &[99], s, now)
                );
            }
        }
    }
}
