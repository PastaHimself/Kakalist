//! Isolated QA surface only. Never accepts a URL or changes a library/queue/profile.
use eframe::egui;
use rodio::{buffer::SamplesBuffer, OutputStream, OutputStreamBuilder, Sink};
use std::{sync::mpsc, time::Duration};
struct Output {
    sink: Sink,
    _stream: OutputStream,
}
pub struct Remote {
    port: u16,
    rx: Option<mpsc::Receiver<Result<Vec<f32>, String>>>,
    output: Option<Output>,
    state: String,
}
fn pcm(b: &[u8]) -> Result<Vec<f32>, String> {
    const MSG: &str = "Rejected audio: expected bounded canonical mono 8000 Hz PCM WAV.";
    if b.len() < 46
        || b.len() > 512 * 1024
        || &b[..4] != b"RIFF"
        || &b[8..16] != b"WAVEfmt "
        || &b[36..40] != b"data"
    {
        return Err(MSG.into());
    }
    let n = |p| u32::from_le_bytes(b[p..p + 4].try_into().unwrap()) as usize;
    if n(4) != b.len() - 8
        || n(16) != 16
        || &b[20..24] != b"\x01\x00\x01\x00"
        || n(24) != 8000
        || n(28) != 16000
        || &b[32..36] != b"\x02\x00\x10\x00"
        || n(40) != b.len() - 44
        || n(40) % 2 != 0
        || n(40) > 16_000 * 20
    {
        return Err(MSG.into());
    }
    Ok(b[44..]
        .chunks_exact(2)
        .map(|p| f32::from(i16::from_le_bytes([p[0], p[1]])) / 32768.)
        .collect())
}
impl Remote {
    pub fn new(port: u16) -> Self {
        Self {
            port,
            rx: None,
            output: None,
            state: "Ready; no request sent.".into(),
        }
    }
    fn play(&mut self) -> Result<(), String> {
        if self.rx.is_some() || self.output.is_some() {
            return Ok(());
        }
        let port = self.port;
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("bounded-remote-fixture".into())
            .spawn(move || {
                let r = kakalist_player::media_range::fixture_wave(port)
                    .map_err(|_| "Range fetch refused or invalid.".to_owned())
                    .and_then(|b| pcm(&b));
                let _ = tx.send(r);
            })
            .map_err(|_| "Could not start remote audio worker")?;
        self.rx = Some(rx);
        self.state = "Loading generated WAV…".into();
        Ok(())
    }
    fn poll(&mut self) -> Result<(), String> {
        if let Some(rx) = &self.rx {
            let r = match rx.try_recv() {
                Ok(r) => r,
                Err(mpsc::TryRecvError::Empty) => return Ok(()),
                Err(_) => Err("Remote audio worker stopped.".into()),
            };
            self.rx = None;
            let samples = r?;
            let mut stream = OutputStreamBuilder::open_default_stream()
                .map_err(|_| "Audio output unavailable.")?;
            stream.log_on_drop(false);
            let sink = Sink::connect_new(stream.mixer());
            sink.append(SamplesBuffer::new(1, 8000, samples));
            self.output = Some(Output {
                sink,
                _stream: stream,
            });
            self.state = "Playing.".into();
        }
        if self.output.as_ref().is_some_and(|o| o.sink.empty()) {
            self.output = None;
            self.state = "Finished (EOF).".into();
        }
        Ok(())
    }
    pub fn draw(&mut self, ctx: &egui::Context) {
        if let Err(e) = self.poll() {
            self.state = e;
        }
        egui::CentralPanel::default().show(ctx,|u|{
        u.heading("Remote audio · generated QA fixture");u.label("Explicit one-shot HTTP Range request to the local test server. This is not a provider stream or a Library track.");
        if u.button("Play fixture [F6]").clicked()||u.input_mut(|i|i.consume_key(egui::Modifiers::NONE,egui::Key::F6)){if let Err(e)=self.play(){self.state=e;}}
        if u.button("Seek to 4 seconds [F7]").clicked()||u.input_mut(|i|i.consume_key(egui::Modifiers::NONE,egui::Key::F7)){if let Some(o)=&self.output{self.state=if o.sink.try_seek(Duration::from_secs(4)).is_ok(){"Seeked to 4 s.".into()}else{"Seek rejected.".into()};}}
        u.label(&self.state);
    });
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
            "Generated remote audio | {}",
            self.state
        )));
        ctx.request_repaint_after(Duration::from_millis(50));
    }
}
