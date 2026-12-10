#![forbid(unsafe_code)]
mod first_run;
use kakalist_player::playback::{play_queue, Ffplay, LocalMedia, PathScope, QueueEvent};
use kakalist_player::playlist::Playlist;
use std::ffi::OsString;
use std::fs::OpenOptions;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const HELP: &str = "Kakalist native offline playlist player
  kakalist start (keyboard-first local Library)
  kakalist library export-csv ID NEW_FILE.csv (reversible spreadsheet-safe text)
  kakalist library list | import PLAYLIST | inspect ID | play ID [--start N] | export ID NEW_FILE
  kakalist library archive ID | archived | restore ID
  kakalist library room import NAME EXPORTED_ROOM_DB | list | playlists NAME | tracks NAME PLAYLIST_ID
  kakalist library room albums NAME | album-tracks NAME ALBUM_ID | song-artists NAME SONG_ID
  kakalist inspect PLAYLIST
  kakalist export PLAYLIST NEW_FILE
  kakalist play PLAYLIST [--start N] [--allow-outside]

inspect reads M3U/M3U8 without fetching online entries. export writes a new UTF-8
M3U beside the source, preserving relative paths; existing files are never replaced.
play needs ffprobe and ffplay on PATH. It plays only local files inside the playlist
directory by default. Failed entries are reported; any failure gives a nonzero exit.";
fn parent(path: &Path) -> io::Result<PathBuf> {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()
}
fn export(src: &Path, to: &Path, list: &Playlist) -> io::Result<()> {
    if parent(src)? != parent(to)? {
        return Err(io::Error::other(
            "export beside the source to preserve relative track references",
        ));
    }
    let file = OpenOptions::new().write(true).create_new(true).open(to)?;
    let mut out = BufWriter::new(file);
    let result = list
        .write(&mut out)
        .and_then(|_| out.flush())
        .and_then(|_| out.get_ref().sync_all());
    drop(out);
    if result.is_err() {
        let _ = std::fs::remove_file(to);
    }
    result
}
fn run(args: Vec<OsString>) -> Result<(), String> {
    let command = args.first().and_then(|x| x.to_str()).unwrap_or("");
    if command == "start" && args.len() == 1 {
        return first_run::run().map_err(|e| e.to_string());
    }
    if args.is_empty() || (args.len() == 1 && matches!(command, "-h" | "--help" | "help")) {
        println!("{HELP}");
        return Ok(());
    }
    if command == "bridge-app-session-v1" && args.len() == 1 {
        let dir = std::env::var_os("KAKALIST_LIBRARY_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or("explicit profile required")?;
        let lib = kakalist_player::library::Library::open_existing(dir)
            .map_err(|_| "unavailable profile")?;
        return kakalist_player::library::session_host::serve(
            &lib,
            io::stdin().lock(),
            io::stdout().lock(),
        )
        .map_err(|_| "offline session unavailable".to_owned());
    }
    #[cfg(feature = "room-library")]
    if command == "bridge-catalog-v1" && args.len() == 1 {
        let path = std::env::var_os("KAKALIST_LIBRARY_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or("select an explicit absolute catalog profile")?;
        let lib = kakalist_player::library::Library::open_existing(path)
            .map_err(|_| "catalog profile unavailable")?;
        return kakalist_player::room_library::browser::bridge(
            &lib,
            io::stdin().lock(),
            io::stdout().lock(),
        )
        .map_err(|e| e.to_string());
    }
    #[cfg(any(feature = "native-http", feature = "room-library"))]
    if command == "bridge-offline-deck-v1" && args.len() == 1 {
        return kakalist_player::offline_deck::bridge(io::stdin().lock(), io::stdout().lock())
            .map_err(|e| e.to_string());
    }
    #[cfg(feature = "native-http")]
    if command == "bridge-media-range-v1" && args.len() == 1 {
        return kakalist_player::media_range::bridge(
            io::stdin().lock(),
            BufWriter::new(io::stdout().lock()),
            kakalist_player::media_range::production,
        )
        .map_err(|e| e.to_string());
    }
    #[cfg(feature = "native-http")]
    if command == "bridge-public-browse-v1" && args.len() == 1 {
        return kakalist_player::public_browse::bridge(io::stdin().lock(), io::stdout().lock())
            .map_err(|e| e.to_string());
    }
    #[cfg(feature = "native-http")]
    if command == "bridge-anon-search-v2" && args.len() == 1 {
        return kakalist_player::search_transport::bridge_v2(
            io::stdin().lock(),
            BufWriter::new(io::stdout().lock()),
        )
        .map_err(|e| e.to_string());
    }
    #[cfg(feature = "native-http")]
    if command == "bridge-anon-search-v1" && args.len() == 1 {
        return kakalist_player::search_transport::bridge(
            io::stdin().lock(),
            BufWriter::new(io::stdout().lock()),
        )
        .map_err(|e| e.to_string());
    }
    if command == "bridge-search-v1" && args.len() == 1 {
        return kakalist_player::search::protocol(
            io::stdin().lock(),
            BufWriter::new(io::stdout().lock()),
        )
        .map_err(|e| e.to_string());
    }
    if command == "bridge-m3u-v1" && args.len() == 2 {
        let list = Playlist::open(Path::new(&args[1])).map_err(|e| e.to_string())?;
        return kakalist_player::wire::write_playlist(
            &mut BufWriter::new(io::stdout().lock()),
            &list,
        )
        .map_err(|e| e.to_string());
    }
    if command == "library" {
        use kakalist_player::library::Library;
        let lib = Library::open_default().map_err(|e| e.to_string())?;
        if args.get(1).and_then(|v| v.to_str()) == Some("room") {
            #[cfg(feature = "room-library")]
            return kakalist_player::room_library::command(&lib, &args[2..]);
            #[cfg(not(feature = "room-library"))]
            return Err("rebuild the CLI with --features room-library".into());
        }
        match (args.get(1).and_then(|v| v.to_str()), args.len()) {
            (Some(op @ ("archive" | "restore")), 3) => {
                let id = args[2].to_str().ok_or("invalid ID")?;
                if op == "archive" {
                    lib.archive(id)
                } else {
                    lib.restore_archived(id)
                }
                .map_err(|e| e.to_string())?;
                println!("{op} completed: {id}");
                return Ok(());
            }
            (Some(op @ ("list" | "archived")), 2) => {
                let ix = (if op == "archived" {
                    lib.archived()
                } else {
                    lib.list()
                })
                .map_err(|e| e.to_string())?;
                for e in ix.entries {
                    println!("{}\t{}\t{}", e.id, e.name().escape_debug(), e.tracks);
                }
                for w in ix.warnings {
                    eprintln!("Warning: {w}");
                }
                return Ok(());
            }
            (Some("export-csv"), 4) => {
                return kakalist_player::table::export_safe_csv(
                    &lib,
                    args[2].to_str().ok_or("invalid ID")?,
                    Path::new(&args[3]),
                )
                .map_err(|e| e.to_string());
            }
            (Some("import"), 3) => {
                let i = lib.import(Path::new(&args[2])).map_err(|e| e.to_string())?;
                println!(
                    "{}\t{}\t{}",
                    i.entry.id,
                    if i.replaced { "updated" } else { "imported" },
                    i.entry.tracks
                );
                return Ok(());
            }
            (Some(op @ ("export" | "inspect" | "play")), n) if n >= 3 => {
                let (e, l) = lib
                    .load(args[2].to_str().ok_or("invalid ID")?)
                    .map_err(|e| e.to_string())?;
                return dispatch(op, &args[1..], &e.source, l);
            }
            _ => return Err(HELP.into()),
        }
    }
    if !matches!(command, "inspect" | "export" | "play") || args.len() < 2 {
        return Err(HELP.into());
    }
    let src = Path::new(&args[1]);
    let list = Playlist::open(src).map_err(|e| format!("cannot read playlist: {e}"))?;
    dispatch(command, &args, src, list)
}
fn dispatch(command: &str, args: &[OsString], src: &Path, list: Playlist) -> Result<(), String> {
    match command {
        "inspect" if args.len() == 2 => {
            let mut out = io::stdout().lock();
            for (i, t) in list.tracks().iter().enumerate() {
                writeln!(
                    out,
                    "{}\t{}\t{}\t{}",
                    i + 1,
                    t.artist().escape_debug(),
                    t.title().escape_debug(),
                    t.reference().escape_debug()
                )
                .map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        "export" if args.len() == 3 => {
            export(src, Path::new(&args[2]), &list).map_err(|e| format!("export failed: {e}"))
        }
        "play" => {
            let mut scope = PathScope::PlaylistDirectory;
            let mut start = 1;
            let mut opts = args[2..].iter();
            while let Some(opt) = opts.next() {
                match opt.to_str() {
                    Some("--allow-outside") => scope = PathScope::AllowExternalLocalFiles,
                    Some("--start") => {
                        start = opts
                            .next()
                            .and_then(|x| x.to_str())
                            .and_then(|s| s.parse().ok())
                            .ok_or("--start needs a positive track number")?
                    }
                    _ => return Err(HELP.into()),
                }
            }
            let media = LocalMedia::new(src, scope).map_err(|e| e.to_string())?;
            let result = play_queue(&list, &media, start, &mut Ffplay, |ev| match ev {
                QueueEvent::Playing { position, track } => eprintln!(
                    "Playing {position}/{}: {}",
                    list.tracks().len(),
                    track.title().escape_debug()
                ),
                QueueEvent::Failed {
                    position,
                    track,
                    reason,
                } => eprintln!(
                    "Track {position} [{}]: {}",
                    track.reference().escape_debug(),
                    reason.escape_debug()
                ),
            })?;
            let summary = format!("Played {}; failed {}.", result.played, result.failed);
            if result.failed > 0 {
                Err(summary)
            } else {
                eprintln!("{summary}");
                Ok(())
            }
        }
        _ => Err(HELP.into()),
    }
}
fn main() -> ExitCode {
    match run(std::env::args_os().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
