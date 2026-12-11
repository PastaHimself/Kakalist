//! Compose bounded pre-ranked lists; do not generate, fetch or authorize a catalog here.
//! Input keys are nonzero and exact within one immutable profile/policy/catalog snapshot.
//! No vector similarity, fuzzy title/artist merge, score tuning, provider API or playback action.
use std::collections::{BTreeMap, BTreeSet};

pub const LANE_MAX: usize = 256;
pub const CATALOG_MAX: usize = 1024;
pub const LIMIT_MAX: usize = 20;
const ARTIST_CAP: usize = 2;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Origin {
    UserAuthoredLocal,
    LicensedOffline,
    ProviderResponse,
    Unknown,
}
impl Origin {
    fn permitted(self) -> bool {
        matches!(self, Self::UserAuthoredLocal | Self::LicensedOffline)
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hearing {
    UnheardInLocalHistory,
    Heard,
    Unknown,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Policy {
    Allowed,
    Blocked,
    Unknown,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Availability {
    Confirmed,
    Unavailable,
    Unknown,
}
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub media: u32,
    /// Optional, *verified recording-level* cross-source equivalence. No title/artist guesses.
    pub trusted_recording: Option<u32>,
    pub artist: u32,
    pub hearing: Hearing,
    pub policy: Policy,
    pub availability: Availability,
}
#[derive(Clone, Copy)]
pub struct Lane<'a> {
    pub origin: Origin,
    pub ranked: &'a [u32],
}
pub struct Inputs<'a> {
    pub local_consent: bool,
    /// Permission for the authority snapshot itself, independent of lane origins.
    pub catalog_origin: Origin,
    pub catalog: &'a [Entry],
    pub recent_seed: Option<u32>,
    pub taste_seed: Option<u32>,
    pub recent: Lane<'a>,
    pub taste: Lane<'a>,
    pub library: Lane<'a>,
    pub limit: usize,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Recent,
    Taste,
    Library,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pick {
    pub media: u32,
    pub source: Source,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reject {
    NoConsent,
    NoCatalogPermission,
    InvalidBound,
    AmbiguousCatalog,
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Identity {
    Media(u32),
    Recording(u32),
}
impl Entry {
    fn identity(self) -> Identity {
        self.trusted_recording
            .map_or(Identity::Media(self.media), Identity::Recording)
    }
}
#[derive(Default)]
struct Group {
    artist: Option<u32>,
    artist_conflict: bool,
    disallowed: bool,
    not_unheard: bool,
}
/// Relative order survives within each lane. Unfillable slots are omitted, never paid back
/// with replay or unapproved data. Consumers must recheck current rights before use.
pub fn compose(input: Inputs<'_>) -> Result<Vec<Pick>, Reject> {
    assemble(input, false)
}
/// Experimental soft quotas: preserve the entire strict prefix, then redistribute unused slots
/// among the remaining eligible unheard entries in recent/taste/library rotation.
pub fn compose_soft(input: Inputs<'_>) -> Result<Vec<Pick>, Reject> {
    assemble(input, true)
}
fn assemble(input: Inputs<'_>, redistribute: bool) -> Result<Vec<Pick>, Reject> {
    if !input.local_consent {
        return Err(Reject::NoConsent);
    }
    if !input.catalog_origin.permitted() {
        return Err(Reject::NoCatalogPermission);
    }
    let lanes = [input.recent, input.taste, input.library];
    if !(1..=LIMIT_MAX).contains(&input.limit)
        || input.catalog.len() > CATALOG_MAX
        || lanes
            .iter()
            .any(|l| l.origin.permitted() && l.ranked.len() > LANE_MAX)
    {
        return Err(Reject::InvalidBound);
    }
    let mut by_id = BTreeMap::new();
    let mut groups = BTreeMap::<Identity, Group>::new();
    for row in input.catalog {
        if row.media == 0
            || row.trusted_recording == Some(0)
            || by_id.insert(row.media, row).is_some()
        {
            return Err(Reject::AmbiguousCatalog);
        }
        let g = groups.entry(row.identity()).or_default();
        if row.artist != 0 {
            if g.artist.is_some_and(|a| a != row.artist) {
                g.artist_conflict = true;
            }
            g.artist = Some(row.artist);
        }
        g.disallowed |= row.policy != Policy::Allowed;
        g.not_unheard |= row.hearing != Hearing::UnheardInLocalHistory;
    }
    let seed = |id: Option<u32>, lane: Lane<'_>| {
        if !lane.origin.permitted() {
            return None;
        }
        let row = by_id.get(&id?)?;
        let key = row.identity();
        let g = groups.get(&key)?;
        (row.availability == Availability::Confirmed
            && !g.disallowed
            && !g.artist_conflict
            && row.artist != 0)
            .then_some(key)
    };
    let recent = seed(input.recent_seed, input.recent);
    let taste = seed(input.taste_seed, input.taste);
    let enabled = [
        recent.is_some(),
        taste.is_some() && taste != recent,
        input.library.origin.permitted(),
    ];
    let mut used: BTreeSet<_> = recent.into_iter().chain(taste).collect();
    let mut artists = BTreeMap::<u32, usize>::new();
    let mut pos = [0; 3];
    let mut out = Vec::with_capacity(input.limit);
    let order = [0, 1, 2, 0, 1, 0, 2, 1, 0, 2];
    let sources = [Source::Recent, Source::Taste, Source::Library];
    let mut next = |lane: usize| {
        if !enabled[lane] {
            return None;
        }
        while let Some(&id) = lanes[lane].ranked.get(pos[lane]) {
            pos[lane] += 1;
            let Some(row) = by_id.get(&id) else {
                continue;
            };
            let identity = row.identity();
            let g = &groups[&identity];
            if row.availability != Availability::Confirmed
                || row.artist == 0
                || g.artist_conflict
                || g.disallowed
                || g.not_unheard
                || used.contains(&identity)
                || artists.get(&row.artist).copied().unwrap_or(0) >= ARTIST_CAP
            {
                continue;
            }
            used.insert(identity);
            *artists.entry(row.artist).or_default() += 1;
            return Some(Pick {
                media: id,
                source: sources[lane],
            });
        }
        None
    };
    for &lane in order.iter().cycle().take(input.limit) {
        if let Some(pick) = next(lane) {
            out.push(pick);
        }
    }
    if redistribute {
        while out.len() < input.limit {
            let start = out.len();
            for lane in 0..3 {
                if let Some(pick) = next(lane) {
                    out.push(pick);
                }
                if out.len() == input.limit {
                    break;
                }
            }
            if out.len() == start {
                break;
            }
        }
    }
    Ok(out)
}
