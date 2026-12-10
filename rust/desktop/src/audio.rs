//! The session service owns the queue and durable cursor; this adapter reports Rodio source positions.
use kakalist_player::{library::app_session::ApplicationSessionV1, transport::Phase};
use rodio::{Decoder, OutputStream, OutputStreamBuilder, Sink, Source};
use std::{fs::File, io::Read, time::Duration};
type R<T> = Result<T, String>;
pub struct Player {
    session: ApplicationSessionV1,
    sink: Sink,
    stream: OutputStream,
    ready: bool,
}
impl Player {
    pub fn new(session: ApplicationSessionV1) -> R<Self> {
        let mut stream = OutputStreamBuilder::open_default_stream()
            .map_err(|e| format!("Audio output unavailable: {e}"))?;
        stream.log_on_drop(false);
        let sink = Sink::connect_new(stream.mixer());
        let mut p = Self {
            session,
            sink,
            stream,
            ready: false,
        };
        p.load()?;
        Ok(p)
    }
    fn load(&mut self) -> R<()> {
        self.ready = false;
        let path = self.session.media()?;
        let mut f = File::open(&path).map_err(|_| "Local media is missing")?;
        if f.metadata().map_err(|_| "Cannot inspect media")?.len() > 512 * 1024 * 1024 {
            return Err("Media exceeds WAV file size limit".into());
        }
        let mut sig = [0u8; 12];
        f.read_exact(&mut sig)
            .map_err(|_| "Cannot read WAV header")?;
        if &sig[..4] != b"RIFF" || &sig[8..] != b"WAVE" {
            return Err("Choose a standalone local WAV file for the native player".into());
        }
        use std::io::Seek;
        f.rewind().map_err(|_| "Cannot rewind file")?;
        let decoder = Decoder::try_from(f).map_err(|e| format!("Cannot decode WAV: {e}"))?;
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
    pub fn label(&self) -> String {
        format!(
            "Track {}/{} | {} | {} ms",
            self.session.index() + 1,
            self.session.count(),
            if self.sink.is_paused() {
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
        let _ = self.close();
        self.sink.stop();
    }
}
