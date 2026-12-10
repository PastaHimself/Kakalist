//! Local playback transition state. Output reports positions; Rust owns selection, bounds, intent,
//! generation and terminal transitions. No wall-clock extrapolation or assumption that an issued seek succeeded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Loading,
    Playing,
    Paused,
    Seeking,
    Finished,
}
#[derive(Debug)]
pub struct Transport {
    len: usize,
    index: usize,
    generation: u64,
    phase: Phase,
    paused: bool,
    position: u64,
    duration: u64,
    target: Option<u64>,
}
impl Transport {
    pub fn new(len: usize, index: usize) -> Option<Self> {
        (index < len).then_some(Self {
            len,
            index,
            generation: 1,
            phase: Phase::Loading,
            paused: false,
            position: 0,
            duration: 0,
            target: None,
        })
    }
    pub fn index(&self) -> usize {
        self.index
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn paused(&self) -> bool {
        self.paused
    }
    pub fn position(&self) -> u64 {
        self.position
    }
    pub fn duration(&self) -> u64 {
        self.duration
    }
    pub fn open(&mut self, g: u64, duration: u64) -> bool {
        if g != self.generation || self.phase != Phase::Loading || duration == 0 {
            return false;
        }
        self.duration = duration;
        self.phase = if self.paused {
            Phase::Paused
        } else {
            Phase::Playing
        };
        true
    }
    pub fn set_paused(&mut self, g: u64, paused: bool) {
        if g != self.generation || matches!(self.phase, Phase::Finished | Phase::Loading) {
            return;
        }
        self.paused = paused;
        if self.target.is_none() {
            self.phase = if paused {
                Phase::Paused
            } else {
                Phase::Playing
            };
        }
    }
    pub fn seek(&mut self, delta: i64) -> Option<u64> {
        if matches!(self.phase, Phase::Loading | Phase::Finished) {
            return None;
        }
        let from = self.target.unwrap_or(self.position);
        let t = from.saturating_add_signed(delta).min(self.duration);
        self.target = Some(t);
        self.phase = Phase::Seeking;
        Some(t)
    }
    pub fn observed(&mut self, g: u64, ms: u64) {
        if g != self.generation || matches!(self.phase, Phase::Loading | Phase::Finished) {
            return;
        }
        let at = ms.min(self.duration);
        if let Some(t) = self.target {
            if at.abs_diff(t) > 400 {
                return;
            }
            self.target = None;
            self.phase = if self.paused {
                Phase::Paused
            } else {
                Phase::Playing
            };
        }
        self.position = at;
    }
    pub fn jump(&mut self, delta: i32) -> bool {
        if self.phase == Phase::Finished {
            return false;
        }
        let next = self.index.saturating_add_signed(delta as isize);
        if next >= self.len {
            self.phase = Phase::Finished;
            self.target = None;
            return false;
        }
        self.index = next;
        self.generation += 1;
        self.position = 0;
        self.duration = 0;
        self.target = None;
        self.phase = Phase::Loading;
        true
    }
    pub fn eof(&mut self, g: u64) -> bool {
        if g != self.generation || self.phase == Phase::Finished {
            return false;
        }
        self.jump(1)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_events_dont_change_duplicate_occurrences_or_selection() {
        let mut t = Transport::new(2, 0).unwrap();
        let a = t.generation();
        assert!(t.open(a, 5000));
        t.observed(a, 1020);
        assert!(t.jump(1));
        let b = t.generation();
        assert!(!t.eof(a));
        assert!(t.open(b, 4000));
        t.observed(a, 3500);
        assert_eq!(t.position(), 0);
        assert!(!t.eof(b));
        assert_eq!(t.phase(), Phase::Finished);
    }
    #[test]
    fn pause_seek_ack_and_jump_boundaries() {
        let mut t = Transport::new(2, 0).unwrap();
        assert!(t.open(1, 3000));
        t.observed(1, 1000);
        t.set_paused(1, true);
        assert_eq!(t.seek(10_000), Some(3000));
        t.observed(1, 1000);
        assert_eq!(t.phase(), Phase::Seeking);
        assert_eq!(t.position(), 1000);
        t.observed(1, 2999);
        assert_eq!(t.phase(), Phase::Paused);
        assert_eq!(t.seek(-5000), Some(0));
        t.observed(1, 0);
        assert!(t.jump(-1));
        assert_eq!(t.index(), 0);
        assert!(t.open(2, 3000));
        assert_eq!(t.phase(), Phase::Paused);
        assert!(Transport::new(0, 0).is_none());
    }
}
