//! Offline evaluation adapter. One tab-separated numeric ABI frame per line in, zero-based
//! candidate positions separated by tabs out (empty line for no results, ERR for invalid).
//! Earmarked for synthetic IDs or licensed public fixture data, not a listening-history exporter.
use kakalist_player::recommend::{
    feedback::Signal,
    local::{compute, Generation},
    wire::{decode, rank_frame, rank_variant, Variant, MAX_WORDS},
    Track,
};
use std::collections::BTreeSet;
/// Caller prefilters the exact same candidate pool for all arms (including seed exclusions).
/// Held-out context rows allow the pinned baseline to resolve genuine, previously seen seeds.
/// No changes to the production baseline and no inference of likes from qualified listens.
fn baseline(words: &[i64]) -> Option<Vec<i32>> {
    let frame = decode(words)?;
    let mut catalog = frame.tracks;
    let blocked: BTreeSet<_> = frame.denied.iter().copied().collect();
    let mut seeds = Vec::new();
    let mut seen = BTreeSet::new();
    for e in frame.observations.iter().rev() {
        if e.at_secs > frame.now
            || blocked.contains(&e.item.track)
            || !matches!(
                e.signal,
                Signal::Like | Signal::Completed | Signal::PassiveCompletion | Signal::Engaged
            )
            || !seen.insert(e.item.track)
        {
            continue;
        }
        seeds.push(e.item.track);
        if frame.positions[e.item.track as usize].is_none() {
            catalog.push(Track {
                id: e.item.track,
                artist: e.item.artist,
                tags: e.item.tags,
                popularity: 0,
                released: 0,
            });
        }
        if seeds.len() == 32 {
            break;
        }
    }
    let out = compute(
        &catalog,
        &seeds,
        &frame.denied,
        frame.limit,
        &Generation::default(),
        0,
    )
    .ok()?;
    out.ids
        .into_iter()
        .map(|id| frame.positions[id as usize])
        .collect()
}
use std::io::{self, BufRead, Read, Write};
fn main() -> io::Result<()> {
    let compare = match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => 0,
        [s] if s == "--baseline" => 1,
        [s] if s == "--familiar" => 2,
        _ => {
            return Err(io::Error::other(
                "expected no flag, --baseline, or --familiar",
            ))
        }
    };
    let mut input = io::stdin().lock();
    let mut output = io::BufWriter::new(io::stdout().lock());
    let mut bytes = Vec::new();
    const MAX_LINE: usize = MAX_WORDS * 22 + 1;
    loop {
        bytes.clear();
        let n = (&mut input)
            .take((MAX_LINE + 1) as u64)
            .read_until(b'\n', &mut bytes)?;
        if n == 0 {
            break;
        }
        if n > MAX_LINE {
            if bytes.last() != Some(&b'\n') {
                input.skip_until(b'\n')?;
            }
            writeln!(output, "ERR")?;
            output.flush()?;
            continue;
        }
        let result = std::str::from_utf8(&bytes).ok().and_then(|line| {
            let fields: Vec<_> = line
                .trim_end()
                .split('\t')
                .take(MAX_WORDS + 1)
                .map(str::parse::<i64>)
                .collect::<Result<_, _>>()
                .ok()?;
            match compare {
                1 => baseline(&fields),
                2 => rank_variant(&fields, Variant::FamiliarExperiment),
                _ => rank_frame(&fields),
            }
        });
        if let Some(indices) = result {
            for (i, p) in indices.iter().enumerate() {
                if i > 0 {
                    write!(output, "\t")?;
                }
                write!(output, "{p}")?;
            }
            writeln!(output)?;
        } else {
            writeln!(output, "ERR")?;
        }
        output.flush()?;
    }
    Ok(())
}
