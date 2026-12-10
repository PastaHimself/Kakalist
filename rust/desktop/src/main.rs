#![forbid(unsafe_code)]
mod audio;
#[cfg(feature="fixture-audio")]
mod remote_audio;
mod decode;
mod discovery;
mod mapper;
#[cfg(target_os = "linux")]
mod media_keys;
use audio::Player;
use eframe::egui;
use kakalist_player::{
    library::{app_session::ApplicationSessionV1, Entry, Library},
    playlist::Playlist,
    table,
};
use std::{path::Path, time::Duration};
struct App {
    #[cfg(feature="fixture-audio")]
    remote:Option<remote_audio::Remote>,
    lib: Library,
    entries: Vec<Entry>,
    selected: Option<usize>,
    list: Option<Playlist>,
    track: usize,
    path: String,
    player: Option<Player>,
    message: String,
    editing: bool,
    check: Option<u8>,
    mapping: Option<mapper::Mapper>,
    archived: bool,
    export_path: Option<String>,
    discovery: discovery::Discovery,
    public: bool,
    #[cfg(target_os = "linux")]
    media: Option<media_keys::Bus>,
}
type R<T> = Result<T, String>;
impl App {
    fn new(lib: Library) -> Self {
        let mut a = Self {
            #[cfg(feature="fixture-audio")]
            remote:None,
            lib,
            entries: vec![],
            selected: None,
            list: None,
            track: 0,
            path: String::new(),
            player: None,
            message: "No account needed. Select a local playlist to begin.".into(),
            editing: false,
            check: None,
            mapping: None,
            archived: false,
            export_path: None,
            discovery: discovery::Discovery::new(),
            public: false,
            #[cfg(target_os = "linux")]
            media: None,
        };
        if let Err(e) = a.reload(None) {
            a.message = e;
        }
        a
    }
    fn reload(&mut self, id: Option<String>) -> R<()> {
        let ix = if self.archived {
            self.lib.archived()
        } else {
            self.lib.list()
        }
        .map_err(|e| e.to_string())?;
        self.selected = None;
        self.list = None;
        self.track = 0;
        self.entries = ix.entries;
        if !ix.warnings.is_empty() {
            self.message = format!("{} saved playlists could not be read.", ix.warnings.len());
        }
        if let Some(i) = id
            .and_then(|v| self.entries.iter().position(|e| e.id == v))
            .or_else(|| (!self.entries.is_empty()).then_some(0))
        {
            self.select(i)?;
        }
        Ok(())
    }
    fn select(&mut self, i: usize) -> R<()> {
        let id = &self.entries.get(i).ok_or("Unknown playlist")?.id;
        if self.archived {
            self.selected = Some(i);
            self.list = None;
            self.track = 0;
            return Ok(());
        }
        let (_, p) = self.lib.load(id).map_err(|e| e.to_string())?;
        if p.tracks().len() > 512 {
            return Err("This native view supports up to 512 tracks.".into());
        }
        // Commit identity, visible rows and cursor together, only after validation.
        self.selected = Some(i);
        self.list = Some(p);
        self.track = 0;
        Ok(())
    }
    fn import(&mut self) -> R<()> {
        let p = Path::new(&self.path);
        if !p.is_absolute() {
            return Err("Enter an absolute local file path.".into());
        }
        let file = if table::is_table(p) {
            let sheet = table::file(p).map_err(|e| e.to_string())?;
            self.mapping = Some(mapper::Mapper::new(p.to_path_buf(), sheet)?);
            self.message = "Map columns and confirm; no changes saved.".into();
            return Ok(());
        } else if p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("m3u") || e.eq_ignore_ascii_case("m3u8"))
        {
            self.lib.import_offline_m3u(p)
        } else {
            return Err("Choose an M3U/M3U8 or Kakalist safe CSV file.".into());
        }
        .map_err(|e| e.to_string())?;
        self.archived = false;
        self.reload(Some(file.entry.id))?;
        self.message = format!("Imported {} tracks.", file.entry.tracks);
        self.path.clear();
        Ok(())
    }
    fn confirm_mapping(&mut self) -> R<()> {
        let m = self.mapping.as_ref().ok_or("No pending import.")?;
        let result = m.mapping().and_then(|map| {
            self.lib
                .import_table(&m.path, &m.hash, map)
                .map_err(|e| e.to_string())
        });
        match result {
            Ok(saved) => {
                self.mapping = None;
                self.archived = false;
                self.path.clear();
                self.reload(Some(saved.entry.id))?;
                self.message = format!("Imported {} tracks.", saved.entry.tracks);
                Ok(())
            }
            Err(e) => {
                if let Some(m) = &mut self.mapping {
                    m.error = e.clone();
                }
                Err(e)
            }
        }
    }
    fn move_selected(&mut self) -> R<()> {
        let id = &self
            .entries
            .get(self.selected.ok_or("Select a playlist first.")?)
            .ok_or("No selection")?
            .id;
        if self.archived {
            self.lib.restore_archived(id)
        } else {
            self.lib.archive(id)
        }
        .map_err(|e| e.to_string())?;
        self.message = if self.archived {
            "Restored selected playlist."
        } else {
            "Archived selected playlist."
        }
        .into();
        self.reload(None)
    }
    fn browse_archive(&mut self) -> R<()> {
        self.archived = !self.archived;
        self.reload(None)?;
        self.message = format!(
            "{} {} playlists",
            self.entries.len(),
            if self.archived { "archived" } else { "saved" }
        );
        Ok(())
    }
    fn export(&mut self) -> R<()> {
        let to = self.export_path.as_deref().ok_or("No destination")?;
        let id = &self
            .entries
            .get(self.selected.ok_or("Select a playlist first.")?)
            .ok_or("No selection")?
            .id;
        table::export_safe_csv(&self.lib, id, Path::new(to)).map_err(|e| e.to_string())?;
        self.export_path = None;
        self.message = "Exported safe CSV.".into();
        Ok(())
    }
    fn play(&mut self, restore: bool) -> R<()> {
        if self.archived {
            return Err("Restore archived playlists before playing.".into());
        }
        if let Some(mut old) = self.player.take() {
            old.close()?;
        }
        let s = if restore {
            ApplicationSessionV1::restore(&self.lib)
        } else {
            let i = self.selected.ok_or("Select a playlist first.")?;
            ApplicationSessionV1::start(&self.lib, &self.entries[i].id, self.track)
        }
        .map_err(|e| e.to_string())?;
        let id = s.playlist_id().to_owned();
        let track = s.index();
        // Validate that this view can represent the exact requested occurrence BEFORE
        // opening an output device. A core/CLI snapshot can exceed the GUI limit.
        let i = self.entries.iter().position(|e| e.id == id)
            .ok_or("Saved playlist is not in this library view.")?;
        self.select(i)?;
        let p = Player::new(s)?;
        self.track = track;
        self.player = Some(p);
        self.message = if restore {
            "Restored paused. Press Space to resume."
        } else {
            "Playing local audio."
        }
        .into();
        Ok(())
    }
    fn action(&mut self, f: impl FnOnce(&mut Self) -> R<()>) {
        if let Err(e) = f(self) {
            self.message = e;
        }
    }
    fn control(&mut self, f: impl FnOnce(&mut Player) -> R<()>) {
        self.action(|s| f(s.player.as_mut().ok_or("No active playback.")?));
    }
}
impl App {
    fn public_panel(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx,|u|{
            u.heading("Public music discovery");u.label("Optional. Search sends only the query to YouTube Music when you submit. No account, cookies, history or artwork requests. Public results cannot be played here.");
            let back=u.button("Back to offline Library [F8]").clicked()||u.input_mut(|i|i.consume_key(egui::Modifiers::NONE,egui::Key::F8));
            if back{self.discovery.clear();self.public=false;self.message="Offline Library.".into();return;}
            let d=&mut self.discovery;
            let mut consent=d.consent;let changed=u.checkbox(&mut consent,"Allow this visit's anonymous searches [F9]").changed();
            if changed||u.input_mut(|i|i.consume_key(egui::Modifiers::NONE,egui::Key::F9)){if !changed{consent = !consent;}
                if !consent{d.enter();}else{d.consent=true;d.message="Type a query and explicitly submit.".into();}}
            u.label("Song search");let edit=u.add(egui::TextEdit::singleline(&mut d.query).char_limit(256));if u.input(|i|i.key_pressed(egui::Key::F2)){edit.request_focus();}
            let submit=u.button("Search songs [Ctrl+Enter]").clicked()||u.input_mut(|i|i.consume_key(egui::Modifiers::CTRL,egui::Key::Enter));
            if submit{if let Err(e)=d.submit(){d.message=e;}}
            let more=u.add_enabled(d.has_more(),egui::Button::new("Next page [Ctrl+N]")).clicked()||u.input_mut(|i|i.consume_key(egui::Modifiers::CTRL,egui::Key::N));
            if more{if let Err(e)=d.more(){d.message=e;}}
            u.label(&d.message);u.separator();egui::ScrollArea::vertical().show(u,|u|{for song in &d.rows{u.label(format!("{} • {}{}",song.title,song.artist,if song.restricted{" (unavailable from provider)"}else{""}));}});
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!("Kakalist discovery | {}",d.message)));
        });
    }
    fn library_panel(&mut self, ctx: &egui::Context, u: &mut egui::Ui) {
        if u.button("Public discovery [F8]").clicked()
            || u.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F8))
        {
            self.discovery.enter();
            self.public = true;
            return;
        }
        #[cfg(target_os = "linux")]
        if u.button(if self.media.is_some() {
            "Disable system media controls [F10]"
        } else {
            "Allow system media controls this visit [F10]"
        })
        .clicked()
            || u.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F10))
        {
            if self.media.take().is_some() {
                self.message = "System controls disabled.".into()
            } else {
                match media_keys::Bus::open() {
                    Ok(bus) => {
                        self.media = Some(bus);
                        self.message = "System controls active for this visit.".into()
                    }
                    Err(e) => self.message = e,
                }
            }
        }
        u.heading("Kakalist Offline");
        u.label("Local playlists • native WAV / FLAC / Vorbis • no sign-in");
        u.horizontal(|u| {
            u.label("Playlist path");
            let edit = u.text_edit_singleline(&mut self.path);
            if ctx.input(|i| i.key_pressed(egui::Key::F2)) {
                edit.request_focus();
            }
            self.editing = edit.has_focus();
            if u.button("Import").clicked()
                || edit.lost_focus() && u.input(|i| i.key_pressed(egui::Key::Enter))
            {
                ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
                self.action(Self::import);
            }
        });
        u.label("F2: enter path   ↑/↓: choose track   Enter: play   Space: pause/resume   ←/→: seek 2 s   R: restore paused");
        u.separator();
        u.columns(2, |cols| {
            cols[0].heading(if self.archived {
                "Archived playlists"
            } else {
                "Saved playlists"
            });
            let mut next = None;
            egui::ScrollArea::vertical()
                .id_salt("lists")
                .max_height(260.)
                .show(&mut cols[0], |u| {
                    for (i, e) in self.entries.iter().enumerate() {
                        if u.selectable_label(self.selected == Some(i), e.name())
                            .clicked()
                        {
                            next = Some(i);
                        }
                    }
                });
            if let Some(n) = next {
                self.action(|s| s.select(n));
            }
            cols[1].heading("Tracks");
            egui::ScrollArea::vertical()
                .id_salt("tracks")
                .max_height(260.)
                .show(&mut cols[1], |u| {
                    if let Some(p) = &self.list {
                        for (i, t) in p.tracks().iter().enumerate() {
                            if u.selectable_label(
                                self.track == i,
                                format!("{}. {}  {}  {}", i + 1, t.title(), t.artist(), t.album()),
                            )
                            .clicked()
                            {
                                self.track = i;
                            }
                        }
                    }
                });
        });
        u.separator();
        let k =
            |key| !self.editing && !ctx.wants_keyboard_input() && ctx.input(|i| i.key_pressed(key));
        let (play, toggle, restore, left, right, up, down) = (
            k(egui::Key::Enter),
            k(egui::Key::Space),
            k(egui::Key::R),
            k(egui::Key::ArrowLeft),
            k(egui::Key::ArrowRight),
            k(egui::Key::ArrowUp),
            k(egui::Key::ArrowDown),
        );
        if up {
            self.track = self.track.saturating_sub(1);
        }
        if down {
            self.track = (self.track + 1).min(
                self.list
                    .as_ref()
                    .map_or(0, |p| p.tracks().len().saturating_sub(1)),
            );
        }
        u.horizontal(|u| {
            if u.button("Play selected").clicked() || play {
                self.action(|s| s.play(false));
            }
            if u.button("Pause / Resume").clicked() || toggle {
                self.control(Player::toggle);
            }
            if u.button("−2 seconds").clicked() || left {
                self.control(|p| p.seek(-2000));
            }
            if u.button("+2 seconds").clicked() || right {
                self.control(|p| p.seek(2000));
            }
            if u.button("Restore paused").clicked() || restore {
                self.action(|s| s.play(true));
            }
        });
        u.horizontal(|u| {
            if u.button("Stop & save [S]").clicked()
                || (!self.editing && u.input(|i| i.key_pressed(egui::Key::S)))
            {
                if let Some(mut p) = self.player.take() {
                    self.action(|app| {
                        p.close()?;
                        app.message = "Stopped; listening position saved.".into();
                        Ok(())
                    });
                }
            }
            if u.add_enabled(
                !self.archived && self.selected.is_some(),
                egui::Button::new("Export CSV [F4]"),
            )
            .clicked()
                || (!self.archived
                    && self.selected.is_some()
                    && u.input(|i| i.key_pressed(egui::Key::F4)))
            {
                self.export_path = Some(String::new());
                self.message = "New CSV destination.".into();
            }
            if u.button(if self.archived {
                "Restore selected [F6]"
            } else {
                "Archive selected [F6]"
            })
            .clicked()
                || u.input(|i| i.key_pressed(egui::Key::F6))
            {
                self.action(Self::move_selected);
            }
            if u.button(if self.archived {
                "Saved playlists [F7]"
            } else {
                "Archived playlists [F7]"
            })
            .clicked()
                || u.input(|i| i.key_pressed(egui::Key::F7))
            {
                self.action(Self::browse_archive);
            }
        });
        let transport = self.player.as_ref().map(Player::label).unwrap_or_default();
        u.label(&transport);
        u.label(&self.message);
        let status = if transport.is_empty() {
            self.message.as_str()
        } else {
            &transport
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
            "Kakalist Offline | {status}"
        )));
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        #[cfg(feature="fixture-audio")]
        if let Some(r)=self.remote.as_mut(){r.draw(ctx);return;}
        if let Some(p) = &mut self.player {
            match p.tick() {
                Ok(true) => (),
                Ok(false) => {
                    self.player.take();
                    self.message = "Queue finished.".into()
                }
                Err(e) => {
                    self.player.take();
                    self.message = e;
                }
            }
        }
        #[cfg(target_os = "linux")]
        if let Some(bus) = self.media.as_ref() {
            if let Err(e) = bus.update(&mut self.player) {
                self.message = e;
            }
        }
        self.discovery.poll();
        if self.public {
            self.public_panel(ctx);
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }
        if self.mapping.is_some() {
            let mut confirm = false;
            let mut cancel = false;
            egui::CentralPanel::default().show(ctx, |u| {
                let m = self.mapping.as_mut().unwrap();
                u.heading("Map local CSV / TSV");
                u.label("Preview only. Review columns before saving.");
                for row in &m.preview {
                    u.label(row);
                }
                u.checkbox(&mut m.header, "Skip first row (header)");
                u.label(
                    "Path, title, artist, album: four column numbers; 0 skips an optional field.",
                );
                let edit = u.text_edit_singleline(&mut m.spec);
                if u.input(|i| i.key_pressed(egui::Key::F3)) {
                    edit.request_focus();
                }
                confirm = u.button("Confirm import (Ctrl+Enter)").clicked()
                    || u.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Enter));
                cancel = u.button("Cancel (Esc)").clicked()
                    || u.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
                u.label(&m.error);
            });
            if cancel {
                self.mapping = None;
                self.message = "Import cancelled; library unchanged.".into();
            } else if confirm {
                self.action(Self::confirm_mapping);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
                "Kakalist Offline | {}",
                self.message
            )));
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }
        if self.export_path.is_some() {
            let mut ok = false;
            let mut cancel = false;
            egui::CentralPanel::default().show(ctx,|u|{u.heading("Export spreadsheet-safe CSV");u.label("Enter a new .csv filename beside the original playlist. Existing files will not be replaced.");let ed=u.text_edit_singleline(self.export_path.as_mut().unwrap());ed.request_focus();
                ok=u.button("Export (Enter)").clicked()||u.input_mut(|i|i.consume_key(egui::Modifiers::NONE,egui::Key::Enter));cancel=u.button("Cancel (Esc)").clicked()||u.input_mut(|i|i.consume_key(egui::Modifiers::NONE,egui::Key::Escape));u.label(&self.message);});
            if cancel {
                self.export_path = None;
                self.message = "Export cancelled.".into();
            } else if ok {
                self.action(Self::export);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
                "Kakalist Offline | {}",
                self.message
            )));
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }
        egui::CentralPanel::default().show(ctx, |u| self.library_panel(ctx, u));
        if let Some(frame) = self.check.as_mut() {
            *frame = frame.saturating_add(1);
            if *frame == 3 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            }
            if let Some((w, h, colors)) = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some((
                        image.size[0],
                        image.size[1],
                        image
                            .pixels
                            .iter()
                            .map(|p| p.to_array())
                            .collect::<std::collections::BTreeSet<_>>()
                            .len(),
                    )),
                    _ => None,
                })
            }) {
                if w >= 400 && h >= 240 && colors > 20 {
                    println!("KAKALIST_NATIVE_WINDOW {w} {h} {colors}");
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}
fn main() -> eframe::Result {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if matches!(args.as_slice(), [f] if f == "--build-info") {
        let kind = if cfg!(any(feature = "fixture-search",feature="fixture-audio")) {
            "fixture"
        } else {
            "normal"
        };
        println!(
            "KAKALIST_DESKTOP_BUILD 1 {} {kind}",
            env!("CARGO_PKG_VERSION")
        );
        return Ok(());
    }
    #[cfg(feature = "fixture-search")]
    let fixture = matches!(args.as_slice(),[f] if f=="--fixture-search");
    #[cfg(not(feature = "fixture-search"))]
    let fixture = false;
    #[cfg(feature="fixture-audio")]
    let audio_port=match args.as_slice(){[f,p] if f=="--fixture-audio"=>p.to_str().and_then(|v|v.parse::<u16>().ok()).filter(|v|*v>=1024),_=>None};
    #[cfg(not(feature="fixture-audio"))]
    let audio_port:Option<u16>=None;
    let check = matches!(args.as_slice(),[f,_] if f=="--check-window");
    let lib = if check {
        let path = Path::new(&args[1]);
        if !path.is_absolute() {
            return Err(eframe::Error::AppCreation(
                "absolute empty scratch directory required".into(),
            ));
        }
        std::fs::read_dir(path).and_then(|mut i| {
            if i.next().is_none() {
                Library::open_existing(path.to_path_buf())
            } else {
                Err(std::io::Error::other("profile must be empty"))
            }
        })
    } else if args.is_empty() || fixture || audio_port.is_some() {
        Library::open_default()
    } else {
        return Err(eframe::Error::AppCreation("usage: kakalist-desktop".into()));
    }
    .map_err(|e| eframe::Error::AppCreation(Box::new(e)))?;
    eframe::run_native(
        "Kakalist Offline",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([820., 520.]),
            ..Default::default()
        },
        Box::new(move |_| {
            let mut app = App::new(lib);
            #[cfg(feature="fixture-audio")]
            if let Some(port)=audio_port{app.remote=Some(remote_audio::Remote::new(port));}
            app.check = check.then_some(0);
            #[cfg(feature = "fixture-search")]
            if fixture {
                app.discovery.use_fixture();
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod selection_tests {
    use super::*;
    #[test]
    fn oversized_legacy_snapshot_never_retargets_visible_duplicate_or_export() {
        let root = std::env::temp_dir().join(format!("kakalist-selection-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let lib = Library::open(root.clone()).unwrap();
        let small = root.join("a.m3u");
        let large = root.join("b.m3u");
        std::fs::write(root.join("match.wav"), b"RIFF\x24\0\0\0WAVE").unwrap();
        std::fs::write(&small, "match.wav\nmatch.wav\n").unwrap();
        std::fs::write(&large, "other.wav\n".repeat(513)).unwrap();
        let good = lib.import(&small).unwrap().entry.id;
        let oversized = lib.import(&large).unwrap().entry.id;
        let mut app = App::new(lib);
        let index = |a: &App, id: &str| a.entries.iter().position(|e| e.id == id).unwrap();
        let selected = index(&app, &good);
        app.select(selected).unwrap();
        app.track = 1;
        assert!(app.select(index(&app, &oversized)).is_err());
        assert_eq!(app.selected, Some(selected));
        assert_eq!(app.track, 1);
        assert_eq!(app.list.as_ref().unwrap().tracks().len(), 2);
        let path = root.join("out.csv");
        app.export_path = Some(path.to_str().unwrap().to_string());
        app.export().unwrap();
        let exported = std::fs::read_to_string(path).unwrap();
        assert_eq!(exported.matches("match.wav").count(), 2);
        assert!(!exported.contains("other.wav"));
        drop(app);
        std::fs::remove_dir_all(root).unwrap();
    }
}
