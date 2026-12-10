//! Pure account-playlist planning. No I/O, credentials, endpoint, media IDs, or titles.
//! All identities are ordinal occurrences in one Kotlin-owned immutable preview.
pub const MAX: usize = 2048;
pub fn plan(order: &[i32], moving: &[i32]) -> Option<Vec<i32>> {
    let n = order.len();
    if n > MAX || moving.len() > n {
        return None;
    }
    let mut seen = vec![false; n];
    let mut selected = vec![false; n];
    for (input, mask) in [(order, &mut seen), (moving, &mut selected)] {
        for &i in input {
            if i < 0 || i as usize >= n || std::mem::replace(&mut mask[i as usize], true) {
                return None;
            }
        }
    }
    let mut cur: Vec<i32> = (0..n as i32).collect();
    let mut ops = vec![];
    for (index, item) in order.iter().enumerate().rev() {
        if !selected[*item as usize] {
            continue;
        }
        let from = cur.iter().position(|x| x == item)?;
        cur.remove(from);
        let to = if let Some(next) = order.get(index + 1) {
            cur.iter().position(|x| x == next)?
        } else {
            cur.len()
        };
        cur.insert(to, *item);
        if from != to {
            ops.extend([from as i32, to as i32])
        }
    }
    (cur == order).then_some(ops)
}
/// 0 missing/wrong type; 1 exactly STATUS_SUCCEEDED; 2 other. No response body enters Rust.
pub fn acknowledged(http: i32, tag: i32) -> bool {
    (200..300).contains(&http) && tag == 1
}
/// Both identifiers are process-local positive ordinals supplied by the Kotlin session owner.
pub fn current_refresh(args: &[i32]) -> bool {
    matches!(args,[started_profile,started_gen,active_profile,active_gen] if *started_profile>0 && *started_gen>0 && started_profile==active_profile && started_gen==active_gen)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn occurrence_sequence_and_bounded_rejections() {
        assert_eq!(plan(&[2, 3, 0, 1], &[0, 1]), Some(vec![1, 3, 0, 2]));
        assert_eq!(plan(&[2, 1, 0], &[1]), None);
        assert_eq!(plan(&[0, 0], &[0]), None);
        assert_eq!(plan(&[0, 1], &[0, 0]), None);
        assert!(plan(&vec![0; MAX + 1], &[]).is_none());
    }
    #[test]
    fn only_positive_http_and_exact_status() {
        for http in [0, 199, 200, 204, 299, 300, 401, 403, 404, 429, 500] {
            for tag in [-1, 0, 1, 2, 3] {
                assert_eq!(
                    acknowledged(http, tag),
                    (200..=299).contains(&http) && tag == 1
                )
            }
        }
    }
}
