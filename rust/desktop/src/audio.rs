//! The session service owns the queue and durable cursor; this adapter reports Rodio source positions.
use crate::decode::Prepared;
use kakalist_player::{library::app_session::ApplicationSessionV1, transport::Phase};
use rodio::{OutputStream, OutputStreamBuilder, Sink};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
    time::Duration,
};
type R<T> = Result<T, String>;
type DecodeJob = (
    Arc<AtomicBool>,
    thread::JoinHandle<()>,
    mpsc::Receiver<R<Prepared>>,
);
pub struct Player {
    #[cfg(target_os = "linux")]
    identity: u64,
    session: ApplicationSessionV1,
    sink: Sink,
    stream: OutputStream,
    ready: bool,
    worker: Option<DecodeJob>,
}
impl Player {
    pub fn new(session: ApplicationSessionV1) -> R<Self> {
        let mut stream = OutputStreamBuilder::open_default_stream()
            .map_err(|e| format!("Audio output unavailable: {e}"))?;
        stream.log_on_drop(false);
        let sink = Sink::connect_new(stream.mixer());
        let mut p = Self {
            #[cfg(target_os = "linux")]
            identity: {
                static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
                NEXT.fetch_add(1, Ordering::Relaxed)
            },
            session,
            sink,
            stream,
            ready: false,
            worker: None,
        };
        p.load()?;
        Ok(p)
    }
    fn load(&mut self) -> R<()> {
        self.ready = false;
        let path = self.session.media()?;
        self.sink.stop();
        self.cancel_worker();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("local-verified-decode".into())
            .spawn(move || {
                let _ = tx.send(crate::decode::prepare(&path, &flag));
            })
            .map_err(|_| "Cannot start local decoder")?;
        self.worker = Some((cancel, worker, rx));
        Ok(())
    }
    fn cancel_worker(&mut self) {
        if let Some((c, w, _)) = self.worker.take() {
            c.store(true, Ordering::Relaxed);
            let _ = w.join();
        }
    }
    fn install(&mut self, decoder: Prepared) -> R<()> {
        let duration = decoder
            .total_duration()
            .ok_or("WAV duration unavailable")?
            .as_millis() as u64;
        let point = self.session.resume_point();
        let g = self.session.generation();
        if !self.session.open(g, duration) {
            return Err("Saved duration no longer matches this track".into());
        }
        self.sink.stop();
        self.sink = Sink::connect_new(self.stream.mixer());
        self.sink.pause();
        self.sink.append(decoder);
        if let Some(p) = point {
            self.sink
                .try_seek(Duration::from_millis(p.position_ms))
                .map_err(|e| format!("Cannot restore position: {e}"))?;
            self.session.set_paused(g, true);
        } else {
            self.sink.play();
        }
        self.ready = true;
        self.observe()
    }
    fn observe(&mut self) -> R<()> {
        self.session
            .observed(
                self.session.generation(),
                self.sink.get_pos().as_millis() as u64,
            )
            .map_err(|_| "Cannot save local position".into())
    }
    pub fn tick(&mut self) -> R<bool> {
        if let Some((_, _, rx)) = &self.worker {
            match rx.try_recv() {
                Ok(data) => {
                    self.cancel_worker();
                    self.install(data?)?;
                }
                Err(mpsc::TryRecvError::Empty) => return Ok(true),
                Err(_) => {
                    return Err(
                        "Local decoder stopped unexpectedly; next track not started.".into(),
                    )
                }
            }
        }
        if !self.sink.empty() {
            self.observe()?;
            return Ok(true);
        }
        let g = self.session.generation();
        if self.session.eof(g) {
            self.load()?;
            Ok(true)
        } else {
            self.session
                .mark_finished()
                .map_err(|_| "Cannot save end of queue")?;
            Ok(false)
        }
    }
    pub fn toggle(&mut self) -> R<()> {
        if !self.ready {
            return Err("Track is still loading.".into());
        }
        let paused = !self.sink.is_paused();
        if paused {
            self.sink.pause()
        } else {
            self.sink.play()
        }
        self.session.set_paused(self.session.generation(), paused);
        self.observe()?;
        self.session.flush().map_err(|e| e.to_string())
    }
    pub fn seek(&mut self, delta: i64) -> R<()> {
        if !self.ready {
            return Err("Track is still loading.".into());
        }
        if let Some(to) = self.session.seek(delta) {
            self.sink
                .try_seek(Duration::from_millis(to))
                .map_err(|e| format!("Seek failed: {e}"))?;
            self.observe()?;
        }
        Ok(())
    }
    pub fn close(&mut self) -> R<()> {
        if self.ready && self.session.phase() != Phase::Finished {
            self.sink.pause();
            self.session.set_paused(self.session.generation(), true);
            self.observe()?;
        }
        self.session.flush().map_err(|e| e.to_string())
    }
    #[cfg(target_os = "linux")]
    pub fn remote_view(&self) -> crate::media_keys::View {
        crate::media_keys::View {
            token: self.identity,
            generation: self.session.generation(),
            index: self.session.index(),
            count: self.session.count(),
            ready: self.ready,
            playing: self.ready && !self.sink.is_paused(),
            position: (self.session.position() as i64).saturating_mul(1000),
            duration: (self.session.duration() as i64).saturating_mul(1000),
        }
    }
    #[cfg(target_os = "linux")]
    pub fn jump(&mut self, step: i32) -> R<()> {
        if self.ready && self.session.jump(step) {
            self.load()?;
        }
        Ok(())
    }
    pub fn label(&self) -> String {
        format!(
            "Track {}/{} | {} | {} ms",
            self.session.index() + 1,
            self.session.count(),
            if !self.ready {
                "Loading"
            } else if self.sink.is_paused() {
                "Paused"
            } else {
                "Playing"
            },
            self.session.position()
        )
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.cancel_worker();
        let _ = self.close();
        self.sink.stop();
    }
}
