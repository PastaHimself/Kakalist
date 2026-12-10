//! Pure reporting policy; no provider metadata, identities, credentials, storage or I/O.
pub fn threshold(duration: i64, minimum: i32, fraction: f32, cap: i32) -> Option<i64> {
    if duration <= 0
        || duration < i64::from(minimum)
        || minimum < 0
        || cap < 0
        || !(0.0..=1.0).contains(&fraction)
    {
        return None;
    }
    let ms = duration.checked_mul(1000)?;
    // The original preference uses a Kotlin Float, not Double. Keep its rounding at boundaries.
    Some(((ms as f32 * fraction) as i64).min(i64::from(cap) * 1000))
}
pub fn retry(now: i64, attempt: i32, retry_after: i64, jitter_ms: i32) -> Option<i64> {
    if now < 0 || attempt < 1 || !(0..10000).contains(&jitter_ms) {
        return None;
    }
    let exp = (attempt - 1).clamp(0, 10) as u32;
    let base = (30000_i64 << exp).min(6 * 60 * 60 * 1000);
    let jitter = i64::from(jitter_ms);
    now.checked_add((base + jitter).max(retry_after))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn policy_boundaries() {
        assert_eq!(threshold(59, 60, 0.5, 240), None);
        assert_eq!(threshold(61, 60, 0.5, 240), Some(30500));
        assert_eq!(threshold(10000, 60, 0.5, 240), Some(240000));
        assert_eq!(threshold(60, 30, f32::NAN, 240), None);
        assert_eq!(retry(10, 1, 0, 3647), Some(33657));
        assert_eq!(retry(0, i32::MAX, 0, 0), Some(21600000));
        assert_eq!(retry(1, 1, 70000, 0), Some(70001));
        assert_eq!(retry(i64::MAX, 2, 0, 0), None);
    }
}
