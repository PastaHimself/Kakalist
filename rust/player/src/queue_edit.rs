//! Occurrence-based edit plans. Keys, metadata, publication, playback and undo remain app-owned.
//! The only identity seen here is the index in ONE immutable pre-edit snapshot.
pub const MAX: usize = 100_000;

pub fn plan(op: i32, len: i32, current: i32, args: &[i32]) -> Option<Vec<i32>> {
    let n = usize::try_from(len).ok().filter(|&n| n <= MAX)?;
    if args.len() > MAX + 2 || current < -1 || current >= len {
        return None;
    }
    let valid = |x: i32| x >= 0 && x < len;
    let mut next = current;
    let order: Vec<i32> = match (op, args) {
        (1, &[from, to]) if valid(from) && valid(to) => {
            let mut out: Vec<_> = (0..len).collect();
            out.remove(from as usize);
            out.insert(to as usize, from);
            out
        }
        (2, seq) if seq.len() == n => {
            let mut used = vec![false; n];
            for &v in seq {
                if !valid(v) || std::mem::replace(&mut used[v as usize], true) {
                    return None;
                }
            }
            seq.to_vec()
        }
        (3, [advance, successor, indices @ ..]) if *advance == 0 || *advance == 1 => {
            let mut removed = vec![false; n];
            for &v in indices {
                if valid(v) {
                    removed[v as usize] = true;
                }
            }
            if !removed.iter().any(|v| *v) {
                return None;
            }
            let out: Vec<_> = (0..len).filter(|&v| !removed[v as usize]).collect();
            next = if *advance == 1 && valid(current) && removed[current as usize] {
                out.iter()
                    .position(|v| v == successor)
                    .map_or(-1, |x| x as i32)
            } else {
                (current - (0..current).filter(|&v| removed[v as usize]).count() as i32)
                    .clamp(-1, out.len() as i32 - 1)
            };
            out
        }
        _ => return None,
    };
    if op != 3 {
        next = order
            .iter()
            .position(|&v| v == current)
            .map_or(-1, |x| x as i32);
    }
    let mut reply = Vec::with_capacity(order.len() + 1);
    reply.push(next);
    reply.extend(order);
    Some(reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn removing_selected_obeys_explicit_successor_and_no_implicit_start() {
        for (args, expected) in [
            (&[1, 3, 1, 2][..], 1),
            (&[1, 2, 1, 2], -1),
            (&[0, 2, 1, 2], 1),
        ] {
            assert_eq!(plan(3, 5, 1, args), Some(vec![expected, 0, 3, 4]));
        }
        assert_eq!(plan(3, 3, -1, &[0, 1, 0]), Some(vec![-1, 1, 2]));
        assert_eq!(plan(3, 1, 0, &[0, -1, 0]), Some(vec![-1]));
    }
    #[test]
    fn exhaustive_occurrence_move_retains_selection() {
        for n in 1..10 {
            for current in -1..n {
                for source in 0..n {
                    for dest in 0..n {
                        let r = plan(1, n, current, &[source, dest]).unwrap();
                        assert_eq!(r[dest as usize + 1], source);
                        if current < 0 {
                            assert_eq!(r[0], -1);
                        } else {
                            assert_eq!(r[r[0] as usize + 1], current);
                        }
                        assert_eq!(plan(2, n, current, &r[1..]), Some(r));
                    }
                }
            }
        }
        for invalid in [[0, 0], [1, 2], [-1, 0]] {
            assert!(plan(2, 2, 0, &invalid).is_none());
        }
        assert!(plan(1, MAX as i32 + 1, 0, &[0, 0]).is_none());
    }
}
