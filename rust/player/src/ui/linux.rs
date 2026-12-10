#[path = "canvas.rs"]
mod canvas;
#[path = "native_transport.rs"]
mod native_transport;
#[path = "session.rs"]
mod session;
use canvas::*;
use kakalist_player::{
    library::{Entry, Library},
    playback::{play_queue, Ffplay, LocalMedia, PathScope, QueueEvent},
    playlist::Playlist,
};
use session::Session;
use std::{path::Path, time::Duration};
use x11rb::{
    connection::Connection,
    protocol::{xproto::*, Event},
    wrapper::ConnectionExt as _,
    COPY_DEPTH_FROM_PARENT, CURRENT_TIME,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
x11rb::atom_manager! { Atoms: AtomsCookie {WM_PROTOCOLS, WM_DELETE_WINDOW, _NET_WM_NAME, UTF8_STRING, CLIPBOARD, KAKALIST_PASTE, _NET_WM_PID,}}
struct View {
    lib: Library,
    entries: Vec<Entry>,
    selected: usize,
    song: usize,
    list: Option<Playlist>,
    input: Option<String>,
    exporting: bool,
    status: String,
    session: Session,
    native_mode: bool,
    native: Option<native_transport::NativeSession>,
}
impl View {
    fn load(&mut self) {
        self.song = 0;
        self.list = None;
        if let Some(e) = self.entries.get(self.selected) {
            match self.lib.load(&e.id) {
                Ok((_, l)) => self.list = Some(l),
                Err(e) => self.status = e.to_string(),
            }
        }
    }
    fn refresh(&mut self, id: Option<String>) -> Result<()> {
        let index = self.lib.list()?;
        self.entries = index.entries;
        if let Some(id) = id {
            self.selected = self.entries.iter().position(|e| e.id == id).unwrap_or(0);
        }
        if let Some(w) = index.warnings.first() {
            self.status = w.clone();
        }
        self.load();
        Ok(())
    }
    fn import(&mut self, p: &str) {
        let path = Path::new(p);
        let r = if kakalist_player::table::is_table(path) {
            kakalist_player::table::file(path).and_then(|s| {
                if !s
                    .rows
                    .first()
                    .is_some_and(|r| kakalist_player::table::is_safe_header(r))
                {
                    return Err(std::io::Error::other(
                        "map third-party CSV columns in kakalist start or the desktop Library",
                    ));
                }
                self.lib
                    .import_table(path, &s.hash, kakalist_player::table::safe_mapping())
            })
        } else {
            self.lib.import(path)
        };
        match r {
            Ok(i) => {
                self.status = format!(
                    "{} {} ({} tracks)",
                    if i.replaced { "Updated" } else { "Imported" },
                    i.entry.name(),
                    i.entry.tracks
                );
                if let Err(e) = self.refresh(Some(i.entry.id)) {
                    self.status = e.to_string();
                }
            }
            Err(e) => self.status = format!("Import failed: {e}"),
        }
    }
    fn capture_path(&mut self, exporting: bool) {
        self.exporting = exporting;
        self.input = Some(String::new());
    }
    fn accept_path(&mut self, p: &str) {
        if !self.exporting {
            self.import(p);
            return;
        }
        let Some(e) = self.entries.get(self.selected) else {
            self.status = "Select a playlist before exporting.".into();
            return;
        };
        self.status = match kakalist_player::table::export_safe_csv(&self.lib, &e.id, Path::new(p))
        {
            Ok(()) => "Saved safe CSV; source unchanged.".into(),
            Err(e) => format!("Export failed: {e}"),
        };
    }
    fn play(&mut self) {
        if let Some(e) = self.entries.get(self.selected) {
            if self.song < e.tracks {
                if self.native_mode {
                    self.native.take();
                    let session =
                        kakalist_player::library::app_session::ApplicationSessionV1::start(
                            &self.lib, &e.id, self.song,
                        )
                        .map_err(|e| e.to_string());
                    self.start_native(session);
                    return;
                }
                match self.session.play(&e.id, self.song + 1) {
                    Ok(()) => self.status = format!("Starting {}", e.name()),
                    Err(err) => self.status = err.to_string(),
                }
            } else {
                self.status = "Playlist is empty".into();
            }
        }
    }
    fn start_native(
        &mut self,
        session: std::result::Result<
            kakalist_player::library::app_session::ApplicationSessionV1,
            String,
        >,
    ) {
        match session.and_then(native_transport::NativeSession::start) {
            Ok(n) => {
                self.native = Some(n);
                self.status = "Opening local audio".into();
            }
            Err(e) => self.status = format!("Session unavailable: {e}"),
        }
    }
    fn resume(&mut self) {
        if !self.native_mode {
            return;
        }
        self.native.take();
        let x = kakalist_player::library::app_session::ApplicationSessionV1::restore(&self.lib)
            .map_err(|e| e.to_string());
        self.start_native(x);
    }
    fn stop(&mut self) {
        self.native.take();
        self.session.stop();
        self.status = "Stopped".into();
    }
    fn draw(&self, c: &mut Canvas) {
        let w = c.w as i32;
        let h = c.h as i32;
        let split = w * 2 / 5;
        let rows = ((h - 150) / 30).max(1) as usize;
        c.rect(0, 0, w, h, BG);
        c.label(
            16,
            8,
            w - 12,
            25.0,
            TEXT,
            if self.native_mode {
                "Local music   R: resume saved   Space: pause   J/L: seek   P/N: track"
            } else {
                "Kakalist   /   Local music"
            },
        );
        for (x, t) in [
            (16, "Import [I]"),
            (160, "Play [Enter]"),
            (318, "Stop [Esc]"),
            (470, "Safe CSV [E]"),
        ] {
            c.rect(x, 49, 134, 30, PANEL);
            c.label(x + 8, 52, x + 130, 16.0, ACCENT, t);
        }
        c.label(16, 88, split - 8, 14.0, MUTED, "PLAYLISTS");
        c.label(split + 10, 88, w - 8, 14.0, MUTED, "TRACKS");
        for (i, e) in self
            .entries
            .iter()
            .enumerate()
            .skip(self.selected.saturating_sub(rows - 1))
            .take(rows)
        {
            let y = 114 + 30 * (i - self.selected.saturating_sub(rows - 1)) as i32;
            if i == self.selected {
                c.rect(8, y, split - 16, 28, SELECT);
            }
            c.label(
                16,
                y + 2,
                split - 10,
                16.0,
                TEXT,
                &format!("{} ({})", e.name(), e.tracks),
            );
        }
        if let Some(l) = &self.list {
            for (i, t) in l
                .tracks()
                .iter()
                .enumerate()
                .skip(self.song.saturating_sub(rows - 1))
                .take(rows)
            {
                let y = 114 + 30 * (i - self.song.saturating_sub(rows - 1)) as i32;
                if i == self.song {
                    c.rect(split + 4, y, w - split - 12, 28, SELECT);
                }
                c.label(
                    split + 10,
                    y + 2,
                    w - 8,
                    16.0,
                    TEXT,
                    &format!("{}. {}   {}", i + 1, t.title(), t.artist()),
                );
            }
        } else {
            c.label(
                split + 12,
                118,
                w - 8,
                16.0,
                MUTED,
                "Import an M3U or M3U8 playlist.",
            );
        }
        c.label(
            14,
            h - 31,
            w - 10,
            16.0,
            if self.status.contains("failed") {
                ERROR
            } else {
                ACCENT
            },
            &self.status,
        );
        if let Some(text) = &self.input {
            c.rect(14, 80, w - 28, 85, PANEL);
            c.label(
                24,
                87,
                w - 24,
                16.0,
                ACCENT,
                if self.exporting {
                    "NEW .csv beside source / Enter to export safe text / Esc cancels"
                } else {
                    "M3U or Kakalist CSV path / Ctrl+V paste / Enter import / Esc cancels"
                },
            );
            c.label(24, 119, w - 24, 17.0, TEXT, text);
        }
    }
}
fn worker(id: &str, n: usize) -> Result<()> {
    let (entry, list) = Library::open_default()?.load(id)?;
    let media = LocalMedia::new(&entry.source, PathScope::PlaylistDirectory)?;
    let r = play_queue(&list, &media, n, &mut Ffplay, |e| match e {
        QueueEvent::Playing { position, track } => {
            eprintln!("Playing {position}: {}", track.title().escape_debug())
        }
        QueueEvent::Failed {
            position, reason, ..
        } => eprintln!("Track {position} failed: {}", reason.escape_debug()),
    })?;
    if r.failed > 0 {
        return Err(format!("Played {}; failed {}.", r.played, r.failed).into());
    }
    Ok(())
}
pub fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--help") {
        println!("kakalist-ui [--import PLAYLIST]\nI: import path; Ctrl+V: paste; left/right: playlist; up/down: track; Enter: play; Esc: stop.\nNative (default, requires mpv): R resume saved, Space pause/resume, J/L ±2 s, P/N previous/next. Set KAKALIST_NATIVE_TRANSPORT=0 for legacy ffplay.");
        return Ok(());
    }
    if let [flag, id, n] = args.as_slice() {
        if flag == "--worker" {
            return worker(id, n.parse()?);
        }
    }
    let import = match args.as_slice() {
        [] => None,
        [flag, p] if flag == "--import" => Some(p),
        _ => return Err("usage: kakalist-ui [--import PLAYLIST]".into()),
    };
    let (conn, screen) = x11rb::connect(None)?;
    let setup = conn.setup();
    let s = &setup.roots[screen];
    let depth = s.root_depth;
    let formats = setup
        .pixmap_formats
        .iter()
        .any(|f| f.depth == depth && f.bits_per_pixel == 32);
    if !formats
        || !s.allowed_depths.iter().flat_map(|d| &d.visuals).any(|v| {
            v.visual_id == s.root_visual
                && v.red_mask == 0xff0000
                && v.green_mask == 0xff00
                && v.blue_mask == 0xff
        })
    {
        return Err("A 24/32-bit true-color X11 visual is required".into());
    }
    let mut c = Canvas::new(setup.image_byte_order == ImageOrder::MSB_FIRST)?;
    c.size(820, 520);
    let win = conn.generate_id()?;
    let gc = conn.generate_id()?;
    let a = Atoms::new(&conn)?.reply()?;
    conn.create_window(
        COPY_DEPTH_FROM_PARENT,
        win,
        s.root,
        0,
        0,
        820,
        520,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new().event_mask(
            EventMask::EXPOSURE
                | EventMask::STRUCTURE_NOTIFY
                | EventMask::BUTTON_PRESS
                | EventMask::KEY_PRESS,
        ),
    )?
    .check()?;
    conn.create_gc(gc, win, &CreateGCAux::new())?;
    conn.change_property32(
        PropMode::REPLACE,
        win,
        a.WM_PROTOCOLS,
        AtomEnum::ATOM,
        &[a.WM_DELETE_WINDOW],
    )?;
    conn.change_property32(
        PropMode::REPLACE,
        win,
        a._NET_WM_PID,
        AtomEnum::CARDINAL,
        &[std::process::id()],
    )?;
    conn.change_property8(
        PropMode::REPLACE,
        win,
        AtomEnum::WM_CLASS,
        AtomEnum::STRING,
        b"kakalist-ui\0Kakalist\0",
    )?;
    let first = setup.min_keycode;
    let keys = conn
        .get_keyboard_mapping(first, setup.max_keycode - first + 1)?
        .reply()?;
    let mut v = View {
        lib: Library::open_default()?,
        entries: vec![],
        selected: 0,
        song: 0,
        list: None,
        input: None,
        exporting: false,
        status: "I: import   ·   ← → playlist   ·   ↑ ↓ track   ·   Enter: play".into(),
        session: Session::new(),
        native_mode: std::env::var("KAKALIST_NATIVE_TRANSPORT").as_deref() != Ok("0"),
        native: None,
    };
    v.refresh(None)?;
    if let Some(p) = import {
        v.import(p);
    }
    conn.map_window(win)?;
    conn.flush()?;
    let mut dirty = true;
    loop {
        while let Some(ev) = conn.poll_for_event()? {
            dirty = true;
            match ev {
                Event::ClientMessage(e)
                    if e.type_ == a.WM_PROTOCOLS && e.data.as_data32()[0] == a.WM_DELETE_WINDOW =>
                {
                    return Ok(())
                }
                Event::DestroyNotify(_) => return Ok(()),
                Event::ConfigureNotify(e) => c.size(e.width, e.height),
                Event::ButtonPress(e) if e.detail == 1 => {
                    let y = e.event_y as i32;
                    let x = e.event_x as i32;
                    if v.input.is_none() {
                        if (49..79).contains(&y) {
                            match x {
                                16..=150 => v.capture_path(false),
                                470..=604 => v.capture_path(true),
                                160..=294 => v.play(),
                                318..=452 => v.stop(),
                                _ => {}
                            }
                        } else if y >= 114 && y < c.h as i32 - 36 {
                            let row = (y as usize - 114) / 30;
                            let rows = ((c.h as i32 - 150) / 30).max(1) as usize;
                            if x < c.w as i32 * 2 / 5 {
                                let n = v.selected.saturating_sub(rows - 1) + row;
                                if n < v.entries.len() {
                                    v.selected = n;
                                    v.load();
                                }
                            } else {
                                let n = v.song.saturating_sub(rows - 1) + row;
                                if v.list.as_ref().is_some_and(|l| n < l.tracks().len()) {
                                    v.song = n;
                                }
                            }
                        }
                    }
                }
                Event::SelectionNotify(e) if e.property == a.KAKALIST_PASTE => {
                    let r = conn
                        .get_property(true, win, a.KAKALIST_PASTE, a.UTF8_STRING, 0, 1024)?
                        .reply()?;
                    if let Some(p) = v.input.as_mut() {
                        if r.bytes_after == 0 {
                            if let Ok(t) = std::str::from_utf8(&r.value) {
                                let t = t.trim_end_matches(['\r', '\n']);
                                if !t.chars().any(char::is_control) && p.len() + t.len() <= 4096 {
                                    p.push_str(t);
                                }
                            }
                        }
                    }
                }
                Event::KeyPress(e) => {
                    let stride = usize::from(keys.keysyms_per_keycode);
                    let idx = usize::from(e.detail.saturating_sub(first)) * stride;
                    let shift = e.state.contains(KeyButMask::SHIFT);
                    let base = keys.keysyms.get(idx).copied().unwrap_or(0);
                    let sym = if shift && stride > 1 {
                        keys.keysyms
                            .get(idx + 1)
                            .copied()
                            .filter(|n| *n != 0)
                            .unwrap_or(base)
                    } else {
                        base
                    };
                    if v.input.is_some() {
                        match sym {
                            0xff1b => v.input = None,
                            0xff0d => {
                                let p = v.input.take().unwrap();
                                v.accept_path(&p)
                            }
                            0xff08 => {
                                v.input.as_mut().unwrap().pop();
                            }
                            0x76 | 0x56 if e.state.contains(KeyButMask::CONTROL) => {
                                conn.convert_selection(
                                    win,
                                    a.CLIPBOARD,
                                    a.UTF8_STRING,
                                    a.KAKALIST_PASTE,
                                    CURRENT_TIME,
                                )?;
                                conn.flush()?;
                            }
                            _ => {
                                let u = if sym >> 24 == 1 {
                                    sym & 0xffffff
                                } else if sym <= 255 {
                                    sym
                                } else {
                                    0
                                };
                                if let Some(ch) = char::from_u32(u).filter(|c| !c.is_control()) {
                                    let p = v.input.as_mut().unwrap();
                                    if p.len() + ch.len_utf8() <= 4096 {
                                        p.push(ch);
                                    }
                                }
                            }
                        }
                    } else {
                        match sym {
                            0x72 | 0x52 => v.resume(),
                            0x69 | 0x49 => v.capture_path(false),
                            0x65 | 0x45 => v.capture_path(true),
                            0x20 | 0x6a | 0x6c | 0x6e | 0x70 if v.native_mode => {
                                use native_transport::Input::*;
                                if let Some(a) = &v.native {
                                    a.input(match sym {
                                        0x20 => Toggle,
                                        0x6a => Seek(-2000),
                                        0x6c => Seek(2000),
                                        0x6e => Next,
                                        _ => Previous,
                                    });
                                }
                            }
                            0xff0d => v.play(),
                            0xff1b => v.stop(),
                            0xff51 => {
                                v.selected = v.selected.saturating_sub(1);
                                v.load()
                            }
                            0xff53 => {
                                v.selected =
                                    (v.selected + 1).min(v.entries.len().saturating_sub(1));
                                v.load()
                            }
                            0xff52 => v.song = v.song.saturating_sub(1),
                            0xff54 => {
                                v.song = (v.song + 1).min(
                                    v.list
                                        .as_ref()
                                        .map_or(0, |p| p.tracks().len().saturating_sub(1)),
                                )
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        if let Some(m) = v
            .native
            .as_ref()
            .and_then(|n| n.poll())
            .or_else(|| v.session.poll())
        {
            v.status = m;
            dirty = true;
        }
        if dirty {
            let name = format!("Kakalist | {}", v.status);
            conn.change_property8(
                PropMode::REPLACE,
                win,
                a._NET_WM_NAME,
                a.UTF8_STRING,
                name.as_bytes(),
            )?;
            conn.change_property8(
                PropMode::REPLACE,
                win,
                AtomEnum::WM_NAME,
                AtomEnum::STRING,
                name.as_bytes(),
            )?;
            v.draw(&mut c);
            c.flush(&conn, win, gc, depth)?;
            dirty = false;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}
