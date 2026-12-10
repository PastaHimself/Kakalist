//! The preview retains only the first rows. The core re-reads the digest on explicit confirmation.
use kakalist_player::table::{self, Mapping, Sheet};
use std::path::PathBuf;
pub struct Mapper {
    pub path: PathBuf,
    pub hash: String,
    pub header: bool,
    pub columns: usize,
    pub spec: String,
    pub preview: Vec<String>,
    pub error: String,
}
impl Mapper {
    pub fn new(path: PathBuf, sheet: Sheet) -> Result<Self, String> {
        if sheet.columns == 0 || sheet.rows.is_empty() {
            return Err("Empty table; library unchanged.".into());
        }
        let h = &sheet.rows[0];
        let safe = table::is_safe_header(h);
        let wanted = [
            &["path", "file", "filename", "file path", "url", "uri"][..],
            &["title", "track name", "song title", "name"],
            &["artist", "artist name", "creator"],
            &["album", "album title"],
        ];
        let mut ids = [0; 4];
        for (i, names) in wanted.iter().enumerate() {
            ids[i] = h
                .iter()
                .position(|s| names.contains(&s.trim().to_ascii_lowercase().as_str()))
                .map_or(0, |i| i + 1);
        }
        let header = safe || ids.iter().any(|v| *v > 0);
        if safe {
            ids = [1, 2, 3, 4];
        } else if !header {
            ids[0] = 1;
        }
        let preview = sheet
            .rows
            .iter()
            .take(4)
            .map(|r| {
                r.iter()
                    .enumerate()
                    .map(|(i, v)| {
                        format!(
                            "{}: {}",
                            i + 1,
                            v.chars().take(70).collect::<String>().escape_debug()
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("   |   ")
            })
            .collect();
        Ok(Self {
            path,
            hash: sheet.hash,
            header,
            columns: sheet.columns,
            spec: ids
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(" "),
            preview,
            error: String::new(),
        })
    }
    pub fn mapping(&self) -> Result<Mapping, String> {
        let n = self
            .spec
            .split_whitespace()
            .map(str::parse::<usize>)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "Enter four column numbers.")?;
        if n.len() != 4 || n[0] == 0 || n.iter().any(|i| *i > self.columns) {
            return Err("Map a valid local path; optional columns may be 0.".into());
        }
        let mut used = std::collections::BTreeSet::new();
        if n.iter().filter(|n| **n > 0).any(|i| !used.insert(i)) {
            return Err("Use different columns; no changes saved.".into());
        }
        Ok(Mapping {
            header: self.header,
            path: n[0] - 1,
            title: n[1].checked_sub(1),
            artist: n[2].checked_sub(1),
            album: n[3].checked_sub(1),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn suggestion_never_saves_or_reuses_one_column_for_two_fields() {
        let sheet: Sheet = table::parse(
            "album;title;path;private\nFirst;One;a.wav;secret",
            false,
            "digest".into(),
        )
        .unwrap();
        let mut m = Mapper::new("test.csv".into(), sheet).unwrap();
        assert_eq!(m.spec, "3 2 0 1");
        assert!(m.header);
        assert_eq!(m.mapping().unwrap().path, 2);
        for spec in ["3 3 0 1", "0 2 0 1", "6 0 0 0", "3,2,0,1", "3 2 1"] {
            m.spec = spec.into();
            assert!(m.mapping().is_err());
        }
    }
}
