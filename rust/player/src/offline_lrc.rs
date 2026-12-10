//! Bounded, line-synced LRC import for an explicitly selected local file. No online service.
use std::{error::Error, fs::File, io::Read, path::Path};
type R<T> = Result<T, Box<dyn Error>>;
const MAX: usize = 65536;
fn stamp(s: &str) -> Option<i64> {
    let (m, rest) = s.split_once(':')?;
    let (sec, frac) = rest.split_once('.').unwrap_or((rest, ""));
    if !(1..=3).contains(&m.len())
        || sec.len() != 2
        || frac.len() > 3
        || ![m, sec, frac]
            .iter()
            .all(|s| s.bytes().all(|c| c.is_ascii_digit()))
    {
        return None;
    }
    let sec = sec.parse::<i64>().ok()?;
    if sec >= 60 {
        return None;
    }
    Some(
        m.parse::<i64>().ok()? * 60000
            + sec * 1000
            + if frac.is_empty() {
                0
            } else {
                frac.parse::<i64>().ok()? * 10i64.pow(3 - frac.len() as u32)
            },
    )
}
fn parse(data: &str) -> R<Vec<(i64, String)>> {
    let mut rows = vec![];
    let mut offset = None;
    if data.len() > MAX
        || data
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err("invalid lyric text".into());
    }
    for line in data.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(v) = line
            .strip_prefix("[offset:")
            .and_then(|s| s.strip_suffix(']'))
        {
            let n = v.trim().parse::<i64>()?;
            if !(-600000..=600000).contains(&n) || offset.replace(n).is_some() {
                return Err("invalid offset".into());
            }
            continue;
        }
        let mut tail = line;
        let mut times = vec![];
        while let Some((t, r)) = tail.strip_prefix('[').and_then(|s| s.split_once(']')) {
            if let Some(ms) = stamp(t) {
                times.push(ms);
                tail = r;
            } else {
                break;
            }
        }
        if times.is_empty() {
            if ["[ar:", "[al:", "[ti:", "[by:", "[length:", "[re:", "[ve:"]
                .iter()
                .any(|t| line.starts_with(t))
                && line.ends_with(']')
            {
                continue;
            }
            return Err("unsupported or malformed LRC".into());
        }
        if tail.len() > 2048 || rows.len() + times.len() > 1024 {
            return Err("too many lyrics".into());
        }
        rows.extend(times.into_iter().map(|t| (t, tail.trim().to_owned())));
    }
    if !rows.iter().any(|(_, s)| !s.is_empty()) {
        return Err("no timed text".into());
    }
    if rows.iter().map(|(_, s)| s.len()).sum::<usize>() > MAX {
        return Err("expanded lyric text too large".into());
    }
    for (ms, _) in &mut rows {
        *ms = (*ms - offset.unwrap_or(0)).max(0);
    }
    rows.sort_by_key(|r| r.0);
    Ok(rows)
}
pub fn read(path: &Path) -> R<Vec<(i64, String)>> {
    if !path.is_absolute()
        || !path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("lrc"))
        || path.canonicalize()? != path
        || !path.symlink_metadata()?.is_file()
    {
        return Err("choose regular LRC".into());
    }
    let f = File::open(path)?;
    let mut bytes = vec![];
    f.take((MAX + 1) as u64).read_to_end(&mut bytes)?;
    parse(std::str::from_utf8(&bytes)?)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_fraction_offset_unicode() {
        assert_eq!(
            parse("\u{feff}[ti:Fixture]\r\n[00:03.2][00:01.045]🎶\n[offset:+45]").unwrap(),
            [(1000, "🎶".into()), (3155, "🎶".into())]
        );
    }
    #[test]
    fn malformed_and_limits() {
        for x in [
            "[00:61]no",
            "untimed",
            "[00:01]x\n[offset:5]\n[offset:6]",
            "[00:00]\u{0}",
            "[00:01]\n",
        ] {
            assert!(parse(x).is_err());
        }
        assert!(parse(&"[00:01]x\n".repeat(1025)).is_err());
    }
}
