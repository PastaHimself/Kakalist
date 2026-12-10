#![forbid(unsafe_code)]
mod audio;
use audio::Player;
use eframe::egui;
use kakalist_player::{
    library::{app_session::ApplicationSessionV1, Entry, Library},
    playlist::Playlist,
    table,
};
use std::{path::Path, time::Duration};
struct App {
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
}
type R<T> = Result<T, String>;
impl App {
    fn new(lib: Library) -> Self {
        let mut a = Self {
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
        };
        if let Err(e) = a.reload(None) {
            a.message = e;
        }
        a
    }
    fn reload(&mut self, id: Option<String>) -> R<()> {
        let ix = self.lib.list().map_err(|e| e.to_string())?;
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
        let (_, p) = self.lib.load(id).map_err(|e| e.to_string())?;
        self.selected = Some(i);
        if p.tracks().len() > 512 {
            return Err("This native view supports up to 512 tracks.".into());
        }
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
            if !sheet.rows.first().is_some_and(|h| table::is_safe_header(h)) {
                return Err(
                    "Use the column mapper in kakalist start for third-party CSV/TSV.".into(),
                );
            }
            self.lib.import_table(p, &sheet.hash, table::safe_mapping())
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
        self.reload(Some(file.entry.id))?;
        self.message = format!("Imported {} tracks.", file.entry.tracks);
        self.path.clear();
        Ok(())
    }
    fn play(&mut self, restore: bool) -> R<()> {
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
        let p = Player::new(s)?;
        if let Some(i) = self.entries.iter().position(|e| e.id == id) {
            self.select(i)?;
        }
        self.track = track;
        self.player = Some(p);
        self.message = if restore {
            "Restored paused. Press Space to resume."
        } else {
            "Playing local WAV."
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
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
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
        egui::CentralPanel::default().show(ctx, |u| {

            u.heading("Kakalist Offline");
            u.label("Local playlists • native WAV playback • no sign-in");
            u.horizontal(|u| {
                u.label("Playlist path");
                let edit=u.text_edit_singleline(&mut self.path);
                if ctx.input(|i|i.key_pressed(egui::Key::F2)){edit.request_focus();}
                self.editing=edit.has_focus();
                if u.button("Import").clicked()||edit.lost_focus()&&u.input(|i|i.key_pressed(egui::Key::Enter)){ctx.input_mut(|i|i.consume_key(egui::Modifiers::NONE,egui::Key::Enter));self.action(Self::import);}
            });
            u.label("F2: enter path   ↑/↓: choose track   Enter: play   Space: pause/resume   ←/→: seek 2 s   R: restore paused");
            u.separator();
            u.columns(2,|cols|{
                cols[0].heading("Saved playlists");
                let mut next=None;egui::ScrollArea::vertical().id_salt("lists").max_height(260.).show(&mut cols[0],|u|{for(i,e)in self.entries.iter().enumerate(){if u.selectable_label(self.selected==Some(i),e.name()).clicked(){next=Some(i);}}});
                if let Some(n)=next{self.action(|s|s.select(n));}
                cols[1].heading("Tracks");egui::ScrollArea::vertical().id_salt("tracks").max_height(260.).show(&mut cols[1],|u|{if let Some(p)=&self.list{for(i,t)in p.tracks().iter().enumerate(){if u.selectable_label(self.track==i,format!("{}. {}",i+1,t.title())).clicked(){self.track=i;}}}});
            });
            u.separator();
            let k=|key|!self.editing && !ctx.wants_keyboard_input()&&ctx.input(|i|i.key_pressed(key));
            let(play,toggle,restore,left,right,up,down)=(k(egui::Key::Enter),k(egui::Key::Space),k(egui::Key::R),k(egui::Key::ArrowLeft),k(egui::Key::ArrowRight),k(egui::Key::ArrowUp),k(egui::Key::ArrowDown));
            if up{self.track=self.track.saturating_sub(1);}
                if down{self.track=(self.track+1).min(self.list.as_ref().map_or(0,|p|p.tracks().len().saturating_sub(1)));}
            u.horizontal(|u| {
                if u.button("Play selected").clicked()||play{self.action(|s|s.play(false));}
                if u.button("Pause / Resume").clicked()||toggle{self.control(Player::toggle);}
                if u.button("−2 seconds").clicked()||left{self.control(|p|p.seek(-2000));}
                if u.button("+2 seconds").clicked()||right{self.control(|p|p.seek(2000));}
                if u.button("Restore paused").clicked()||restore{self.action(|s|s.play(true));}});
            let transport=self.player.as_ref().map(Player::label).unwrap_or_default();
            u.label(&transport);
            u.label(&self.message);
            let status=if transport.is_empty(){self.message.as_str()}else{&transport};ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!("Kakalist Offline | {status}")));
        });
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
    } else if args.is_empty() {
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
            app.check = check.then_some(0);
            Ok(Box::new(app))
        }),
    )
}
