//! Deliberately opt-in control of an already open local queue on this user's local session bus.
use super::audio::Player;
use std::{
    collections::HashMap,
    sync::{mpsc, Arc, Mutex},
};
use zbus::{
    blocking::{connection::Builder, Connection},
    fdo, interface,
    zvariant::{OwnedObjectPath, OwnedValue},
};
const PATH: &str = "/org/mpris/MediaPlayer2";
const IFACE: &str = "org.mpris.MediaPlayer2.Player";
const NAME: &str = "org.mpris.MediaPlayer2.KakalistOffline";
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub token: u64,
    pub generation: u64,
    pub playing: bool,
    pub ready: bool,
    pub index: usize,
    pub count: usize,
    pub position: i64,
    pub duration: i64,
}
impl View {
    fn id(&self) -> OwnedObjectPath {
        OwnedObjectPath::try_from(if self.ready {
            format!(
                "/org/kakalist/Track/t{}_g{}_i{}",
                self.token, self.generation, self.index
            )
        } else {
            "/org/mpris/MediaPlayer2/TrackList/NoTrack".into()
        })
        .expect("constructed object path")
    }
    fn status(&self) -> &str {
        if !self.ready {
            "Stopped"
        } else if self.playing {
            "Playing"
        } else {
            "Paused"
        }
    }
    fn metadata(&self) -> HashMap<String, OwnedValue> {
        let mut m = HashMap::new();
        m.insert("mpris:trackid".into(), OwnedValue::from(self.id().as_ref()));
        if self.ready {
            m.insert("mpris:length".into(), OwnedValue::from(self.duration));
        }
        m
    }
    fn same(&self, v: &Self) -> bool {
        self.ready
            && v.ready
            && (self.token, self.generation, self.index) == (v.token, v.generation, v.index)
    }
}
#[derive(Clone)]
enum Cmd {
    Play,
    Pause,
    Toggle,
    Stop,
    Next,
    Previous,
    Seek(i64),
    Position(OwnedObjectPath, i64),
}
struct Envelope(View, Cmd);
struct Root;
#[interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) -> fdo::Result<()> {
        Err(fdo::Error::NotSupported("No remote activation".into()))
    }
    fn quit(&self) -> fdo::Result<()> {
        Err(fdo::Error::NotSupported("Close the local window".into()))
    }
    #[zbus(property)]
    fn can_quit(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn can_raise(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn identity(&self) -> &str {
        "Kakalist Offline"
    }
    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        vec![]
    }
    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        vec![]
    }
}
struct Remote {
    view: Arc<Mutex<View>>,
    tx: mpsc::SyncSender<Envelope>,
}
impl Remote {
    fn view(&self) -> View {
        self.view.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }
    fn send(&self, cmd: Cmd) -> fdo::Result<()> {
        let v = self.view();
        if !v.ready {
            return Ok(());
        }
        self.tx
            .try_send(Envelope(v, cmd))
            .map_err(|_| fdo::Error::LimitsExceeded("Local controls busy".into()))
    }
}
#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl Remote {
    #[zbus(signal)]
    async fn seeked(
        emitter: &zbus::object_server::SignalEmitter<'_>,
        position: i64,
    ) -> zbus::Result<()>;
    fn play(&self) -> fdo::Result<()> {
        self.send(Cmd::Play)
    }
    fn pause(&self) -> fdo::Result<()> {
        self.send(Cmd::Pause)
    }
    fn play_pause(&self) -> fdo::Result<()> {
        self.send(Cmd::Toggle)
    }
    fn next(&self) -> fdo::Result<()> {
        self.send(Cmd::Next)
    }
    fn previous(&self) -> fdo::Result<()> {
        self.send(Cmd::Previous)
    }
    fn stop(&self) -> fdo::Result<()> {
        self.send(Cmd::Stop)
    }
    fn seek(&self, offset: i64) -> fdo::Result<()> {
        self.send(Cmd::Seek(offset))
    }
    fn set_position(&self, track_id: OwnedObjectPath, position: i64) -> fdo::Result<()> {
        self.send(Cmd::Position(track_id, position))
    }
    fn open_uri(&self, _uri: &str) -> fdo::Result<()> {
        Err(fdo::Error::NotSupported(
            "Remote sources are not accepted".into(),
        ))
    }
    #[zbus(property)]
    fn playback_status(&self) -> String {
        self.view().status().into()
    }
    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedValue> {
        self.view().metadata()
    }
    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        self.view().position
    }
    #[zbus(property)]
    fn rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn volume(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn can_control(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_play(&self) -> bool {
        self.view().ready
    }
    #[zbus(property)]
    fn can_pause(&self) -> bool {
        self.view().ready
    }
    #[zbus(property)]
    fn can_seek(&self) -> bool {
        self.view().ready
    }
    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        let v = self.view();
        v.ready && v.index + 1 < v.count
    }
    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        let v = self.view();
        v.ready && v.index > 0
    }
}
pub struct Bus {
    cn: Connection,
    view: Arc<Mutex<View>>,
    rx: mpsc::Receiver<Envelope>,
}
impl Bus {
    pub fn open() -> Result<Self, String> {
        let addr = std::env::var("DBUS_SESSION_BUS_ADDRESS").map_err(|_| "No local session bus")?;
        if !(addr.starts_with("unix:path=/") || addr.starts_with("unix:abstract="))
            || addr.contains(';')
        {
            return Err("Only a local Unix session bus is accepted".into());
        }
        let view = Arc::new(Mutex::new(View::default()));
        let (tx, rx) = mpsc::sync_channel(24);
        let cn = (|| -> zbus::Result<Connection> {
            Builder::address(addr.as_str())?
                .name(NAME)?
                .serve_at(PATH, Root)?
                .serve_at(
                    PATH,
                    Remote {
                        view: view.clone(),
                        tx,
                    },
                )?
                .build()
        })()
        .map_err(|_| "Cannot register local media controls")?;
        Ok(Self { cn, view, rx })
    }
    fn signal(&self, name: &str, delta: i64) {
        let _ = self
            .cn
            .emit_signal(None::<&str>, PATH, IFACE, name, &(delta,));
    }
    pub fn update(&self, slot: &mut Option<Player>) -> Result<(), String> {
        while let Ok(Envelope(old, cmd)) = self.rx.try_recv() {
            let Some(p) = slot.as_mut() else { continue };
            let v = p.remote_view();
            if !old.same(&v) {
                continue;
            }
            match cmd {
                Cmd::Play if !v.playing => p.toggle()?,
                Cmd::Pause if v.playing => p.toggle()?,
                Cmd::Toggle => p.toggle()?,
                Cmd::Next if v.index + 1 < v.count => p.jump(1)?,
                Cmd::Previous if v.index > 0 => p.jump(-1)?,
                Cmd::Stop => {
                    p.close()?;
                    slot.take();
                }
                Cmd::Seek(us) => {
                    p.seek(us / 1000)?;
                    self.signal("Seeked", p.remote_view().position);
                }
                Cmd::Position(id, us) if id == v.id() && (0..=v.duration).contains(&us) => {
                    p.seek((us - v.position) / 1000)?;
                    self.signal("Seeked", p.remote_view().position);
                }
                _ => (),
            }
        }
        let v = slot.as_ref().map(Player::remote_view).unwrap_or_default();
        let old = {
            let mut guard = self.view.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::replace(&mut *guard, v.clone())
        };
        if old.status() != v.status() || old.id() != v.id() || old.duration != v.duration {
            let changed = HashMap::<String, OwnedValue>::new();
            let invalidated = [
                "PlaybackStatus",
                "Metadata",
                "CanPlay",
                "CanPause",
                "CanSeek",
                "CanGoNext",
                "CanGoPrevious",
            ];
            let _ = self.cn.emit_signal(
                None::<&str>,
                PATH,
                "org.freedesktop.DBus.Properties",
                "PropertiesChanged",
                &(IFACE, changed, invalidated.to_vec()),
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_occurrence_never_controls_reopened_or_reselected_track() {
        let old = View {
            token: 100,
            generation: 2,
            index: 1,
            count: 4,
            ready: true,
            ..View::default()
        };
        for other in [
            View {
                token: 101,
                ..old.clone()
            },
            View {
                index: 2,
                ..old.clone()
            },
            View {
                generation: 3,
                ..old.clone()
            },
            View {
                ready: false,
                ..old.clone()
            },
        ] {
            assert!(!old.same(&other));
            assert_ne!(old.id(), other.id());
        }
        let now = View {
            position: 500000,
            playing: true,
            ..old.clone()
        };
        assert!(old.same(&now));
    }
}
