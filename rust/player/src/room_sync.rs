//! Listen Together policy over one-call opaque ordinal IDs. No I/O or identity retention.
use std::collections::{HashMap, HashSet, VecDeque};
const MAX: usize = 1000;
type Key = (i32, usize);
fn keys(a: &[i32]) -> Vec<Key> {
    let mut counts = HashMap::new();
    a.iter()
        .map(|id| {
            let n = counts.entry(*id).or_insert(0);
            let k = (*id, *n);
            *n += 1;
            k
        })
        .collect()
}
/// Returned indexes address local+canonical; local/remote metadata and track URLs stay out of native code.
pub fn reconcile(p: &[i32], l: &[i32], c: &[i32]) -> Option<Vec<i32>> {
    if [p, l, c]
        .iter()
        .any(|v| v.len() > MAX || v.iter().any(|n| *n < 0 || *n >= 3000))
    {
        return None;
    }
    let p = keys(p);
    let l = keys(l);
    let c = keys(c);
    let ps: HashSet<_> = p.iter().copied().collect();
    let ls: HashSet<_> = l.iter().copied().collect();
    let ci: HashMap<_, _> = c
        .iter()
        .enumerate()
        .map(|(i, k)| (*k, l.len() + i))
        .collect();
    let mut out: Vec<_> = l
        .iter()
        .enumerate()
        .filter(|(_, k)| !ps.contains(*k) || ci.contains_key(*k))
        .map(|(i, k)| (*k, i))
        .collect();
    if l.iter()
        .filter(|k| ps.contains(*k))
        .eq(p.iter().filter(|k| ls.contains(*k)))
    {
        let mut order: VecDeque<_> = c
            .iter()
            .filter(|k| ls.contains(*k) && ps.contains(*k))
            .collect();
        for v in &mut out {
            if ps.contains(&v.0) {
                let k = order.pop_front()?;
                *v = (*k, ci[k]);
            }
        }
    }
    let retained: HashSet<_> = out.iter().map(|(k, _)| *k).collect();
    for (i, k) in c.iter().enumerate() {
        if ps.contains(k) {
            continue;
        }
        let next = c[i + 1..].iter().find(|q| retained.contains(*q));
        let pos = if i == 0 {
            0
        } else {
            next.and_then(|q| out.iter().position(|(key, _)| key == q))
                .unwrap_or(out.len())
        };
        out.insert(pos, (*k, l.len() + i));
    }
    Some(
        out.into_iter()
            .map(|(k, i)| {
                if ps.contains(&k) {
                    ci.get(&k).copied().unwrap_or(i)
                } else {
                    i
                }
            })
            .map(|i| i as i32)
            .collect(),
    )
}
/// Encode no-op=0, seek=1, or bounded soft-correction speed bits and duration. Kotlin retains target.
pub fn drift(current: i64, target: i64, playing: bool, synced: bool) -> Option<i64> {
    if current < 0 || target < 0 {
        return None;
    }
    let d = target - current;
    let n = d.abs();
    if n < 50 {
        return Some(0);
    }
    if !playing || !synced || n > 750 {
        return Some(1);
    }
    let delta = (d as f32 / 20000.).clamp(-0.015, 0.015);
    let duration = ((n as f32 / delta.abs().max(0.001)) as i64).min(60000);
    Some((i64::from((1.0 + delta).to_bits()) << 32) | duration)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn host_keeps_occurrences_and_remote_metadata() {
        assert_eq!(
            reconcile(&[0, 1, 0], &[0, 1, 0], &[1, 2, 0, 0]),
            Some(vec![3, 4, 5, 6])
        );
        assert!(reconcile(&[], &[-1], &[]).is_none());
    }
    #[test]
    fn guest_drift_edges() {
        assert_eq!(drift(1, 50, true, true), Some(0));
        assert!(drift(0, 50, true, true).unwrap() > 1);
        assert_eq!(drift(0, 50, true, false), Some(1));
        assert_eq!(drift(0, 751, true, true), Some(1));
        assert!(drift(-1, 0, true, true).is_none());
    }
}
