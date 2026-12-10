//! Reproducible, generated catalogs only. Truth is hidden from both rankers.
use kakalist_player::recommend::{
    local::{compute, Generation},
    Track,
};
use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::time::Instant;
fn mix(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}
fn main() {
    for (name, n, missing, shift) in [
        ("tune-aligned", 2048, 20, false),
        ("holdout-aligned", 2048, 20, false),
        ("holdout-sparse", 2048, 90, false),
        ("holdout-no-tags", 2048, 100, false),
        ("holdout-shift", 2048, 20, true),
        ("holdout-large", 10000, 75, false),
    ] {
        let mut times = vec![];
        let mut control_times = vec![];
        let mut ndcg = 0.;
        let mut precision = 0.;
        let mut diversity = 0.;
        for k in 0..24u32 {
            let world = if name.starts_with("tune") {
                k + 1
            } else {
                k + 101
            };
            let genre = |id: u32| mix(id % 173 + world * 333) % 8;
            let tags = |id| {
                if mix(id + world * 13) % 100 < missing {
                    0
                } else {
                    (1u64 << genre(id)) | (1 << (8 + mix(id + world) % 4))
                }
            };
            let c: Vec<_> = (0..n)
                .map(|id| Track {
                    id,
                    artist: 1 + id % 173,
                    tags: tags(id),
                    popularity: mix(id + world) as u16,
                    released: id,
                })
                .collect();
            let want = k % 8;
            let split = n / 4;
            let seeds: Vec<_> = (0..split).filter(|id| genre(*id) == want).take(4).collect();
            let blocked: Vec<_> = (0..split)
                .filter(|id| !seeds.contains(id))
                .chain((split..n).step_by(23))
                .collect();
            let deny: BTreeSet<_> = blocked.iter().copied().collect();
            let g = Generation::default();
            let ticket = g.invalidate();
            let start = Instant::now();
            let shelf = compute(&c, &seeds, &blocked, 10, &g, ticket).unwrap().ids;
            times.push(start.elapsed().as_nanos());
            let start = Instant::now();
            let mut control: Vec<_> = c
                .iter()
                .filter(|t| !deny.contains(&t.id) && !seeds.contains(&t.id))
                .map(|t| {
                    let affinity = seeds
                        .iter()
                        .map(|id| {
                            let s = c[*id as usize];
                            let un = (t.tags | s.tags).count_ones();
                            let j = (1000 * (t.tags & s.tags).count_ones())
                                .checked_div(un)
                                .unwrap_or(0);
                            j + 220 * u32::from(s.artist != 0 && s.artist == t.artist)
                        })
                        .max()
                        .unwrap_or(0);
                    (
                        Reverse(affinity),
                        Reverse(t.popularity),
                        Reverse(t.released),
                        t.id,
                    )
                })
                .collect();
            control.sort_unstable();
            let top: Vec<_> = control.iter().take(10).map(|t| t.3).collect();
            control_times.push(start.elapsed().as_nanos());
            assert_eq!(shelf, top);
            let target = if shift { (want + 4) % 8 } else { want };
            let gain = |id| f64::from(genre(id) == target);
            let ideal = (0..10).map(|i| 1. / ((i + 2) as f64).log2()).sum::<f64>();
            ndcg += shelf
                .iter()
                .enumerate()
                .map(|(i, id)| gain(*id) / ((i + 2) as f64).log2())
                .sum::<f64>()
                / ideal;
            precision += shelf.iter().map(|id| gain(*id)).sum::<f64>() / 10.;
            diversity += shelf
                .iter()
                .map(|id| c[*id as usize].artist)
                .collect::<BTreeSet<_>>()
                .len() as f64;
        }
        times.sort();
        control_times.sort();
        println!("{name} nDCG={:.3} precision={:.3} artists={:.2} topK_p95_us={:.0} fullsort_p95_us={:.0} exact_order=24/24",ndcg/24.,precision/24.,diversity/24.,times[22]as f64/1000.,control_times[22]as f64/1000.);
    }
}
