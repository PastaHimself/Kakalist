//! Keyboard-only local Library, independent of window system. No automatic network access or installation.
use kakalist_player::{library::Library, table};
use std::{
    io::{self, BufRead, Write},
    path::PathBuf,
};
fn ask(input: &mut impl BufRead, out: &mut impl Write, s: &str) -> io::Result<Option<String>> {
    write!(out, "{s}: ")?;
    out.flush()?;
    let mut b = vec![];
    use io::Read;
    let n = input.take(8194).read_until(b'\n', &mut b)?;
    if n == 0 {
        return Ok(None);
    }
    if n > 8192 {
        return Err(io::Error::other("input line too long"));
    }
    let t = String::from_utf8(b).map_err(io::Error::other)?;
    Ok(Some(t.trim_end_matches(['\r', '\n']).to_string()))
}
pub fn run() -> io::Result<()> {
    let (lib, mut input, mut out) = (Library::open_default()?, io::stdin().lock(), io::stdout());
    writeln!(out,"Kakalist Offline Library\nFile paths stay on this computer. No account needed.\nI import | B browse | P play | E export safe CSV | Q quit")?;
    let mut selected = None;
    loop {
        let Some(cmd) = ask(&mut input, &mut out, "I/B/P/E/Q")? else {
            break;
        };
        let result = (|| -> io::Result<()> {
            match cmd.trim().to_ascii_uppercase().as_str() {
                "Q" => return Ok(()),
                "I" => {
                    let Some(p) = ask(&mut input, &mut out, "Playlist file path (empty cancels)")?
                        .filter(|v| !v.is_empty())
                    else {
                        return Ok(());
                    };
                    let p = std::path::absolute(PathBuf::from(p))?;
                    let r = if table::is_table(&p) {
                        let sheet = table::file(&p)?;
                        for row in sheet.rows.iter().take(3) {
                            writeln!(
                                out,
                                "{}",
                                row.iter()
                                    .map(|v| v
                                        .chars()
                                        .take(80)
                                        .collect::<String>()
                                        .escape_debug()
                                        .to_string())
                                    .collect::<Vec<_>>()
                                    .join(" | ")
                            )?;
                        }
                        let map = if sheet.rows.first().is_some_and(|r| table::is_safe_header(r)) {
                            writeln!(
                                out,
                                "Recognized Kakalist safe CSV: path, title, artist, album."
                            )?;
                            table::safe_mapping()
                        } else {
                            let Some(v)=ask(&mut input,&mut out,"Column numbers: path title artist album (1-based; 0 skips optional fields)")? else{return Ok(())};
                            let v = v
                                .split_whitespace()
                                .map(str::parse::<usize>)
                                .collect::<Result<Vec<_>, _>>()
                                .map_err(io::Error::other)?;
                            if v.len() != 4 || v[0] == 0 {
                                return Err(io::Error::other(
                                    "choose four column numbers; path required",
                                ));
                            }
                            let header = matches!(
                                ask(&mut input, &mut out, "Skip header? Y/N")?.as_deref(),
                                Some("Y" | "y")
                            );
                            table::Mapping {
                                header,
                                path: v[0] - 1,
                                title: v[1].checked_sub(1),
                                artist: v[2].checked_sub(1),
                                album: v[3].checked_sub(1),
                            }
                        };
                        if !matches!(
                            ask(&mut input, &mut out, "Confirm mapped import? Y/N")?.as_deref(),
                            Some("Y" | "y")
                        ) {
                            return Ok(());
                        }
                        lib.import_table(&p, &sheet.hash, map)?
                    } else {
                        if !p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                            e.eq_ignore_ascii_case("m3u") || e.eq_ignore_ascii_case("m3u8")
                        }) {
                            return Err(io::Error::other("choose M3U/M3U8, CSV or TSV"));
                        }
                        lib.import(&p)?
                    };
                    writeln!(
                        out,
                        "Saved {} tracks: {}",
                        r.entry.tracks,
                        r.entry.name().escape_debug()
                    )?;
                    selected = Some(r.entry.id);
                }
                "B" => {
                    let ix = lib.list()?;
                    for (i, e) in ix.entries.iter().enumerate() {
                        writeln!(
                            out,
                            "{}: {} ({} tracks)",
                            i + 1,
                            e.name().escape_debug(),
                            e.tracks
                        )?;
                    }
                    if ix.entries.is_empty() {
                        writeln!(out, "No playlists yet. Press I to import.")?;
                        return Ok(());
                    }
                    let n = ask(&mut input, &mut out, "Playlist number")?
                        .and_then(|s| s.parse::<usize>().ok())
                        .and_then(|n| n.checked_sub(1));
                    let e = n
                        .and_then(|n| ix.entries.get(n))
                        .ok_or_else(|| io::Error::other("choose a listed number"))?;
                    selected = Some(e.id.clone());
                    let (_, p) = lib.load(&e.id)?;
                    for (i, t) in p.tracks().iter().enumerate() {
                        writeln!(
                            out,
                            "{}: {} / {}",
                            i + 1,
                            t.title().escape_debug(),
                            t.artist().escape_debug()
                        )?;
                    }
                }
                "E" => {
                    let id = selected
                        .as_deref()
                        .ok_or_else(|| io::Error::other("browse or import a playlist first"))?;
                    let Some(dest) = ask(
                        &mut input,
                        &mut out,
                        "New .csv beside your source (safe text cells; never overwrites)",
                    )?
                    .filter(|s| !s.is_empty()) else {
                        return Ok(());
                    };
                    table::export_safe_csv(&lib, id, &std::path::absolute(dest)?)?;
                    writeln!(out, "Saved spreadsheet-safe CSV.")?;
                }
                "P" => {
                    let id = selected
                        .as_deref()
                        .ok_or_else(|| io::Error::other("browse or import a playlist first"))?;
                    let n = ask(&mut input, &mut out, "Start at track number")?
                        .and_then(|n| n.parse::<usize>().ok())
                        .ok_or_else(|| io::Error::other("choose a track number"))?;
                    super::run(
                        ["library", "play", id, "--start", &n.to_string()]
                            .into_iter()
                            .map(Into::into)
                            .collect(),
                    )
                    .map_err(io::Error::other)?;
                    writeln!(out, "Playback finished.")?;
                }
                _ => writeln!(
                    out,
                    "Choose I (import), B (browse), P (play), E (export), or Q (quit)."
                )?,
            };
            Ok(())
        })();
        if let Err(e) = result {
            writeln!(out, "Action failed: {e}")?;
        }
        if cmd.trim().eq_ignore_ascii_case("Q") {
            break;
        }
    }
    Ok(())
}
