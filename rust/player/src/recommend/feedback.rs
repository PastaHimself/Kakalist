//! Signal gate for an opt-in, single-owner recommendation worker. Not a scrobble/analytics feed.
//! The calling playback adapter must provide *audible elapsed time*, not a seek position.
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};

const HISTORY: usize = 96;
/// Host-defined stable ID in this profile's local dictionary, never a request-relative index.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Item {
    pub track: u32,
    pub artist: u32, // 0 means unknown
    pub tags: u64,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Origin {
    Selected,
    Autoplay,
    Unknown,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    Natural,
    UserNext,
    Error,
    Interrupted,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Evidence {
    Like,
    Dislike,
    Playback {
        origin: Origin,
        end: End,
        audible_ms: u32,
        duration_ms: Option<u32>,
    },
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Signal {
    Like,
    Dislike,
    Engaged,
    Completed,
    PassiveCompletion,
    EarlySkip,
}
/// A conservative, testable policy, not validated psychological intent.
/// Brief starts, failures, app interruption and unknown provenance are neutral.
pub fn classify(e: Evidence) -> Option<Signal> {
    match e {
        Evidence::Like => Some(Signal::Like),
        Evidence::Dislike => Some(Signal::Dislike),
        Evidence::Playback {
            origin,
            end,
            audible_ms,
            duration_ms,
        } => {
            if origin == Origin::Unknown || matches!(end, End::Error | End::Interrupted) {
                return None;
            }
            // Avoid assigning a completion or skip to jingles, broken durations or a seek.
            if duration_ms
                .is_some_and(|d| d < 15_000 || u64::from(audible_ms) > u64::from(d) + 2_000)
            {
                return None;
            }
            if matches!(end, End::Natural)
                && audible_ms >= 15_000
                && duration_ms.is_some_and(|d| u64::from(audible_ms) * 5 >= u64::from(d) * 4)
            {
                return Some(if origin == Origin::Autoplay {
                    Signal::PassiveCompletion
                } else {
                    Signal::Completed
                });
            }
            if origin == Origin::Selected && audible_ms >= 30_000 {
                return Some(Signal::Engaged);
            }
            if end == End::UserNext
                && (3_000..15_000).contains(&audible_ms)
                && duration_ms.is_some_and(|d| u64::from(audible_ms) * 4 < u64::from(d))
            {
                return Some(Signal::EarlySkip);
            }
            None
        }
    }
}
/// Process-local capability issued by one profile worker. Never expose in logs or persist it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Epoch(u64);
static NEXT_EPOCH: AtomicU64 = AtomicU64::new(1);
// Process-wide, never reused even when a worker is dropped and recreated.
fn issue_epoch(counter: &AtomicU64) -> Option<Epoch> {
    counter
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
        .ok()
        .map(Epoch)
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Observation {
    pub item: Item,
    pub signal: Signal,
    pub at_secs: u64,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Recorded,
    Neutral,
    NotAllowed,
    DuplicateOrOutOfOrder,
    Invalid,
}
#[derive(Default)]
pub struct Recorder {
    epoch: Option<Epoch>,
    last_seq: u64,
    history: VecDeque<Observation>,
}
impl Recorder {
    /// Start a distinct privacy lifetime. Only owner-authorized changes should invoke this.
    /// Queued callbacks must carry their original epoch; no signals are kept by default.
    pub fn reset(&mut self, allow: bool) -> Option<Epoch> {
        self.epoch = None;
        self.last_seq = 0;
        self.history.clear();
        // Fail closed rather than making an ancient token valid on counter overflow.
        if allow {
            self.epoch = issue_epoch(&NEXT_EPOCH);
        }
        self.epoch
    }
    pub fn record(
        &mut self,
        epoch: Epoch,
        seq: u64,
        at_secs: u64,
        item: Item,
        e: Evidence,
    ) -> Outcome {
        if self.epoch != Some(epoch) {
            return Outcome::NotAllowed;
        }
        if item.track == 0 {
            return Outcome::Invalid;
        }
        // Sequence, not civil time, orders callbacks. Clock rollback must not stop learning.
        // Rankers ignore future anchors and break session affinity across clock reversals.
        if seq <= self.last_seq {
            return Outcome::DuplicateOrOutOfOrder;
        }
        self.last_seq = seq;
        let Some(signal) = classify(e) else {
            return Outcome::Neutral;
        };
        if self.history.len() == HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(Observation {
            item,
            signal,
            at_secs,
        });
        Outcome::Recorded
    }
    /// Rebuild one worker-private view of an already authorized, scope-bound local snapshot.
    /// No public opt-in or I/O is performed by this helper.
    pub(super) fn restore_authorized(
        &mut self,
        epoch: Epoch,
        observations: Vec<Observation>,
    ) -> bool {
        if self.epoch != Some(epoch)
            || observations.len() > HISTORY
            || observations.iter().any(|e| e.item.track == 0)
        {
            return false;
        }
        self.history = observations.into();
        true
    }
    /// Borrowed view, invalidated on a mutable reset. Never cache copies across a privacy boundary.
    pub fn observations(
        &self,
        epoch: Epoch,
    ) -> Option<impl DoubleEndedIterator<Item = &Observation>> {
        (self.epoch == Some(epoch)).then(|| self.history.iter())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn item(n: u32) -> Item {
        Item {
            track: n,
            artist: n,
            tags: 0,
        }
    }
    fn play(origin: Origin, end: End, ms: u32, d: Option<u32>) -> Option<Signal> {
        classify(Evidence::Playback {
            origin,
            end,
            audible_ms: ms,
            duration_ms: d,
        })
    }
    #[test]
    fn distinguish_user_next_from_accident_seek_error_and_interruption() {
        for end in [End::Error, End::Interrupted] {
            assert_eq!(play(Origin::Selected, end, 45000, Some(50000)), None);
        }
        assert_eq!(
            play(Origin::Autoplay, End::UserNext, 1500, Some(120000)),
            None
        );
        assert_eq!(
            play(Origin::Unknown, End::Natural, 90000, Some(90000)),
            None
        );
        assert_eq!(
            play(Origin::Selected, End::Natural, 2000, Some(90000)),
            None
        );
        assert_eq!(
            play(Origin::Selected, End::UserNext, 9000, Some(120000)),
            Some(Signal::EarlySkip)
        );
        assert_eq!(
            play(Origin::Autoplay, End::Natural, 48000, Some(60000)),
            Some(Signal::PassiveCompletion)
        );
        assert_eq!(
            play(Origin::Selected, End::UserNext, 30000, None),
            Some(Signal::Engaged)
        );
        assert_eq!(play(Origin::Autoplay, End::UserNext, 30000, None), None);
        assert_eq!(
            play(Origin::Selected, End::Natural, u32::MAX, Some(90000)),
            None
        );
    }
    #[test]
    fn reset_rejects_stale_events_and_erases_history() {
        let mut r = Recorder::default();
        let a = r.reset(true).unwrap();
        assert_eq!(
            r.record(a, 1, 7, item(20), Evidence::Like),
            Outcome::Recorded
        );
        assert_eq!(
            r.record(a, 1, 8, item(20), Evidence::Like),
            Outcome::DuplicateOrOutOfOrder
        );
        assert_eq!(
            r.record(a, 2, 6, item(20), Evidence::Like),
            Outcome::Recorded
        );
        assert!(r.reset(false).is_none());
        assert!(r.observations(a).is_none());
        let b = r.reset(true).unwrap();
        assert_eq!(r.observations(b).unwrap().count(), 0);
        assert_eq!(
            r.record(a, 2, 9, item(10), Evidence::Like),
            Outcome::NotAllowed
        );
        assert_eq!(r.record(b, 1, 1, item(0), Evidence::Like), Outcome::Invalid);
        assert_eq!(
            r.record(b, 1, 1, item(10), Evidence::Like),
            Outcome::Recorded
        );
    }
    #[test]
    fn bounded_and_neutral_does_not_enter_history() {
        let mut r = Recorder::default();
        let a = r.reset(true).unwrap();
        for i in 1..=200 {
            assert_eq!(
                r.record(a, i, i, item(i as u32), Evidence::Like),
                Outcome::Recorded
            );
        }
        let mut h = r.observations(a).unwrap();
        assert_eq!(h.next().unwrap().item.track, 105);
        assert_eq!(h.count(), 95);
        assert_eq!(
            r.record(
                a,
                201,
                201,
                item(1),
                Evidence::Playback {
                    origin: Origin::Unknown,
                    end: End::Error,
                    audible_ms: 0,
                    duration_ms: None
                }
            ),
            Outcome::Neutral
        );
        assert_eq!(r.observations(a).unwrap().count(), 96);
    }
    #[test]
    fn distinct_worker_capability_and_exhaustion_fail_closed() {
        let old = {
            let mut r = Recorder::default();
            r.reset(true).unwrap()
        };
        let mut a = Recorder::default();
        let new = a.reset(true).unwrap();
        assert!(a.observations(old).is_none());
        assert_eq!(
            a.record(old, 1, 7, item(20), Evidence::Like),
            Outcome::NotAllowed
        );
        assert_eq!(
            a.record(new, 1, 7, item(20), Evidence::Like),
            Outcome::Recorded
        );
        let mut b = Recorder::default();
        let b_ticket = b.reset(true).unwrap();
        assert!(a.observations(b_ticket).is_none());
        assert_eq!(
            b.record(new, 1, 7, item(20), Evidence::Like),
            Outcome::NotAllowed
        );
        let exhausted = AtomicU64::new(u64::MAX - 1);
        assert!(issue_epoch(&exhausted).is_some());
        assert!(issue_epoch(&exhausted).is_none());
        assert!(issue_epoch(&exhausted).is_none());
    }
}
