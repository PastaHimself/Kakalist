//! Entirely synthetic offline ranking evaluation. Run --release for meaningful machine timings.
use kakalist_player::recommend::{rank, Track};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;
fn noise(mut n: u32) -> u32 {
    n ^= n >> 16;
    n = n.wrapping_mul(0x7feb352d);
    n ^= n >> 15;
    n = n.wrapping_mul(0x846ca68b);
    n ^ (n >> 16)
}
fn main() {
    for shifted in [false, true] {
        evaluate(shifted);
    }
}
fn evaluate(shifted: bool) {
    println!(
        "Evaluation: {}",
        if shifted {
            "taste reversal, history held fixed"
        } else {
            "aligned tastes"
        }
    );
    let mut totals = [[0.0; 3]; 6];
    let mut runs = 0;
    let mut times: [Vec<u128>; 6] = Default::default();
    for world in 0..4u32 {
        // Hidden editorial relevance is broad genre + preferred substyle, never chart score.
        // Metadata is deliberately noisy: some rows drop/mislabel genre or have no tags.
        let mut catalog = vec![];
        let mut truth = BTreeMap::new();
        for id in 0..2048u32 {
            let artist = id / 4 + 1;
            let genre = noise(artist + world * 9817) % 8;
            let style = noise(id + world * 1153) % 4;
            let h = noise(id + world * 10789 + 17);
            let observed = if h % 7 == 0 { (genre + 1) % 8 } else { genre };
            let tags = if h % 11 == 0 {
                0
            } else {
                (1 << observed) | (1 << (8 + style)) | (1 << (12 + h % 6))
            };
            catalog.push(Track {
                id,
                artist,
                popularity: (u16::MAX as u32 - (artist * 101).min(65000)) as u16,
                released: id,
                tags,
            });
            truth.insert(id, (genre, style));
        }
        for g in 0..8 {
            let st = (g + world) % 4;
            // Learn from earlier catalog only, evaluate later releases; ignore unavailable rows.
            let seeds: Vec<_> = catalog[..512]
                .iter()
                .filter(|t| truth[&t.id] == (g, st))
                .map(|t| t.id)
                .take(4)
                .collect();
            let excluded: Vec<_> = catalog[..512]
                .iter()
                .filter(|t| !seeds.contains(&t.id))
                .map(|t| t.id)
                .collect();
            let now = Instant::now();
            let ours = rank(&catalog, &seeds, &excluded, 10).unwrap().ids;
            times[0].push(now.elapsed().as_nanos());
            let now = Instant::now();
            let mut popular = catalog[512..].to_vec();
            popular.sort_by_key(|t| (std::cmp::Reverse(t.popularity), t.id));
            let p = popular[..10].iter().map(|t| t.id).collect::<Vec<_>>();
            times[1].push(now.elapsed().as_nanos());
            let now = Instant::now();
            let mut recent = catalog[512..].to_vec();
            recent.sort_by_key(|t| std::cmp::Reverse(t.released));
            let r = recent[..10].iter().map(|t| t.id).collect::<Vec<_>>();
            times[2].push(now.elapsed().as_nanos());
            let now = Instant::now();
            let mut pop_div = catalog[512..].to_vec();
            pop_div.sort_by_key(|t| (std::cmp::Reverse(t.popularity), t.id));
            let mut seen = BTreeSet::new();
            let pd = pop_div
                .iter()
                .filter(|t| seen.insert(t.artist))
                .map(|t| t.id)
                .take(10)
                .collect::<Vec<_>>();
            times[3].push(now.elapsed().as_nanos());
            let now = Instant::now();
            let cold = rank(&catalog[512..], &[], &[], 10).unwrap().ids;
            times[4].push(now.elapsed().as_nanos());
            let now = Instant::now();
            let seed_rows = seeds
                .iter()
                .map(|id| catalog[*id as usize])
                .collect::<Vec<_>>();
            let mut overlap = catalog[512..]
                .iter()
                .map(|t| {
                    let best = seed_rows
                        .iter()
                        .map(|seed| {
                            let union = (seed.tags | t.tags).count_ones();
                            let jaccard = if union > 0 {
                                1000 * (seed.tags & t.tags).count_ones() / union
                            } else {
                                0
                            };
                            jaccard + u32::from(seed.artist != 0 && seed.artist == t.artist) * 220
                        })
                        .max()
                        .unwrap_or(0);
                    (
                        std::cmp::Reverse(best),
                        std::cmp::Reverse(t.popularity),
                        std::cmp::Reverse(t.released),
                        t.id,
                    )
                })
                .collect::<Vec<_>>();
            overlap.sort_unstable();
            let simple = overlap[..10].iter().map(|t| t.3).collect::<Vec<_>>();
            times[5].push(now.elapsed().as_nanos());
            let target = if shifted { (g + 4) % 8 } else { g };
            let gain = |id: u32| {
                let (a, b) = truth[&id];
                if a == target {
                    if b == st {
                        3u32
                    } else {
                        1
                    }
                } else {
                    0
                }
            };
            let dcg = |gs: &[u32]| {
                gs.iter()
                    .enumerate()
                    .map(|(i, g)| ((1 << g) - 1) as f64 / ((i + 2) as f64).log2())
                    .sum::<f64>()
            };
            let mut ideal = catalog[512..]
                .iter()
                .map(|t| gain(t.id))
                .collect::<Vec<_>>();
            ideal.sort_unstable_by(|a, b| b.cmp(a));
            let denom = dcg(&ideal[..10]);
            for (i, s) in [ours, p, r, pd, cold, simple].iter().enumerate() {
                let gains = s.iter().copied().map(gain).collect::<Vec<_>>();
                totals[i][0] += dcg(&gains) / denom;
                totals[i][1] += s
                    .iter()
                    .map(|id| catalog[*id as usize].artist)
                    .collect::<BTreeSet<_>>()
                    .len() as f64;
                totals[i][2] += gains.iter().filter(|n| **n > 0).count() as f64 / 10.;
            }
            runs += 1;
        }
    }
    for ((name, t), timing) in [
        "local",
        "popularity",
        "recent",
        "popularity-unique-artist",
        "cold",
        "seed-overlap",
    ]
    .iter()
    .zip(totals)
    .zip(&mut times)
    {
        timing.sort_unstable();
        println!(
            "{} nDCG@10={:.3} artists@10={:.2} precision@10={:.3} p50={:.1}us p95={:.1}us",
            name,
            t[0] / runs as f64,
            t[1] / runs as f64,
            t[2] / runs as f64,
            timing[timing.len() / 2] as f64 / 1000.,
            timing[(timing.len() * 95).div_ceil(100) - 1] as f64 / 1000.
        );
    }
    println!("{runs} deterministic profiles; 2048 tracks.");
    if shifted {
        return;
    }
    assert!(totals[0][0] > totals[3][0] && totals[0][0] > totals[4][0]);
    assert!(totals[0][0] > totals[1][0] && totals[0][0] > totals[2][0]);
    assert!(totals[0][1] > totals[1][1] && totals[0][1] > totals[2][1]);
}
