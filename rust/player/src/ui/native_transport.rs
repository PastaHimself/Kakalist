//! Explicit opt-in Linux output. A fresh mpv process per occurrence makes old EOF/seek acks
//! unambiguously stale. Playback control is local JSON IPC in an owner-only temporary directory.
use kakalist_player::{library::app_session::ApplicationSessionV1, transport::Phase};
use rustix::process::{kill_process_group, Pid, Signal};
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::Shutdown,
    os::unix::{fs::DirBuilderExt, net::UnixStream, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
type R<T> = Result<T, String>;
static NEXT: AtomicU64 = AtomicU64::new(1);
#[derive(Clone, Copy)]
pub enum Input {
    Toggle,
    Seek(i64),
    Next,
    Previous,
}
pub struct NativeSession {
    cancel: Arc<AtomicBool>,
    tx: SyncSender<Input>,
    status: Arc<Mutex<Option<String>>>,
    worker: Option<JoinHandle<()>>,
}
fn report(to: &Mutex<Option<String>>, msg: String) {
    if let Ok(mut g) = to.lock() {
        *g = Some(msg);
    }
}
impl NativeSession {
    pub fn start(t: ApplicationSessionV1) -> R<Self> {
        let (tx, rx) = mpsc::sync_channel(32);
        let cancel = Arc::new(AtomicBool::new(false));
        let c = cancel.clone();
        let status = Arc::new(Mutex::new(None));
        let s = status.clone();
        let worker = thread::Builder::new()
            .name("kakalist-audio-control".into())
            .spawn(move || operator(t, rx, &c, &s))
            .map_err(|_| "could not start transport worker")?;
        Ok(Self {
            cancel,
            tx,
            status,
            worker: Some(worker),
        })
    }
    pub fn input(&self, i: Input) {
        let _ = self.tx.try_send(i);
    }
    pub fn poll(&self) -> Option<String> {
        self.status.lock().ok()?.take()
    }
}
impl Drop for NativeSession {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}
struct Group(Child);
impl Drop for Group {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            if let Some(pid) = Pid::from_raw(self.0.id() as i32) {
                let _ = kill_process_group(pid, Signal::KILL);
            }
            let _ = self.0.wait();
        }
    }
}
struct Private(PathBuf);
impl Private {
    fn make() -> R<Self> {
        for _ in 0..128 {
            let p = std::env::temp_dir().join(format!(
                "kk-audio-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::DirBuilder::new().mode(0o700).create(&p) {
                Ok(()) => return Ok(Self(p)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(_) => return Err("cannot create private IPC directory".into()),
            }
        }
        Err("IPC directory limit".into())
    }
}
impl Drop for Private {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join("audio.sock"));
        let _ = fs::remove_dir(&self.0);
    }
}
struct Engine {
    write: UnixStream,
    rx: Receiver<Value>,
    events: VecDeque<Value>,
    id: u64,
    reader: Option<JoinHandle<()>>,
    _group: Group,
    _dir: Private,
}
impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.write.shutdown(Shutdown::Both);
        if let Some(r) = self.reader.take() {
            let _ = r.join();
        }
    }
}
// Restrict this initial local-output route to known single-file containers. In particular,
// a local text manifest is never passed to a general URL/playlist autodetector.
fn container(path: &Path) -> R<&'static str> {
    let mut tag = [0u8; 12];
    fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut tag))
        .map_err(|_| "unreadable or empty local audio")?;
    if &tag[..4] == b"RIFF" && &tag[8..12] == b"WAVE" {
        Ok("wav")
    } else if &tag[..4] == b"fLaC" {
        Ok("flac")
    } else if &tag[..4] == b"OggS" {
        Ok("ogg")
    } else if &tag[..3] == b"ID3" || (tag[0] == 0xff && tag[1] & 0xe0 == 0xe0) {
        Ok("mp3")
    } else {
        Err("unsupported local audio container; use WAV, FLAC, Ogg or MP3".into())
    }
}
impl Engine {
    fn start(path: &Path, cancel: &AtomicBool) -> R<Self> {
        let format = container(path)?;
        let media = path.to_str().ok_or("non-UTF-8 media path")?;
        let dir = Private::make()?;
        let sock = dir.0.join("audio.sock");
        let mut group = Group(
            Command::new("mpv")
                .args([
                    "--idle=yes",
                    "--pause",
                    "--no-config",
                    "--load-scripts=no",
                    "--ytdl=no",
                    "--video=no",
                    "--audio-display=no",
                    "--autoload-files=no",
                    "--access-references=no",
                    "--load-unsafe-playlists=no",
                    "--audio-file-auto=no",
                    "--sub-auto=no",
                    "--no-terminal",
                    "--demuxer=lavf",
                    "--demuxer-lavf-o=protocol_whitelist=file",
                ])
                .arg(format!("--demuxer-lavf-format={format}"))
                .arg(format!("--input-ipc-server={}", sock.display()))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .process_group(0)
                .spawn()
                .map_err(|_| "mpv is not installed or cannot start")?,
        );
        let since = Instant::now();
        let mut socket = loop {
            if cancel.load(Ordering::Acquire) {
                return Err("cancelled".into());
            }
            if since.elapsed() > Duration::from_secs(4)
                || group
                    .0
                    .try_wait()
                    .map_err(|_| "backend status failed")?
                    .is_some()
            {
                return Err("mpv failed to initialize local output".into());
            }
            if let Ok(s) = UnixStream::connect(&sock) {
                break s;
            }
            thread::sleep(Duration::from_millis(15));
        };
        socket
            .set_write_timeout(Some(Duration::from_millis(300)))
            .map_err(|_| "IPC timeout unavailable")?;
        let copy = socket.try_clone().map_err(|_| "IPC unavailable")?;
        let (tx, rx) = mpsc::sync_channel(64);
        let reader = thread::spawn(move || {
            let mut r = BufReader::new(copy);
            loop {
                let mut line = Vec::new();
                if (&mut r)
                    .take(16_384)
                    .read_until(b'\n', &mut line)
                    .unwrap_or(0)
                    == 0
                    || line.last() != Some(&b'\n')
                {
                    break;
                }
                let Ok(val) = serde_json::from_slice(&line) else {
                    break;
                };
                if tx.try_send(val).is_err() {
                    break;
                }
            }
        });
        socket.flush().map_err(|_| "IPC unavailable")?;
        let mut e = Self {
            write: socket,
            rx,
            events: VecDeque::new(),
            id: 0,
            reader: Some(reader),
            _group: group,
            _dir: dir,
        };
        e.request(json!(["loadfile", media, "replace"]))?;
        Ok(e)
    }
    fn request(&mut self, cmd: Value) -> R<Value> {
        self.id += 1;
        let req = json!({"command":cmd,"request_id":self.id});
        let mut line = serde_json::to_vec(&req).map_err(|_| "invalid IPC command")?;
        line.push(b'\n');
        self.write
            .write_all(&line)
            .map_err(|_| "audio backend disconnected")?;
        let until = Instant::now() + Duration::from_millis(650);
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err("audio backend acknowledgement timed out".into());
            }
            let v = self
                .rx
                .recv_timeout(left)
                .map_err(|_| "audio backend did not acknowledge")?;
            if v["request_id"].as_u64() == Some(self.id) {
                return if v["error"] == "success" {
                    Ok(v["data"].clone())
                } else {
                    Err("audio backend rejected request".into())
                };
            }
            if v.get("event").is_some() {
                if self.events.len() >= 64 {
                    return Err("audio backend event overflow".into());
                }
                self.events.push_back(v);
            }
        }
    }
    fn event(&mut self) -> Option<Value> {
        self.events.pop_front().or_else(|| self.rx.try_recv().ok())
    }
    fn prop(&mut self, p: &str) -> R<Value> {
        self.request(json!(["get_property", p]))
    }
    fn ms(&mut self, p: &str) -> R<u64> {
        self.prop(p)?
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.0)
            .map(|v| (v * 1000.0).round() as u64)
            .ok_or_else(|| "invalid media position".into())
    }
}
enum Advance {
    Eof,
    Jump(i32),
    Cancelled,
}
fn drive(
    e: &mut Engine,
    t: &mut ApplicationSessionV1,
    rx: &Receiver<Input>,
    c: &AtomicBool,
    status: &Mutex<Option<String>>,
    total: usize,
) -> R<Advance> {
    let g = t.generation();
    let started = Instant::now();
    let mut seek_started = None;
    let mut rate = 0u64;
    let mut observed_at = Instant::now();
    loop {
        if c.load(Ordering::Acquire) {
            return Ok(Advance::Cancelled);
        }
        for cmd in rx.try_iter() {
            match cmd {
                Input::Next => return Ok(Advance::Jump(1)),
                Input::Previous => return Ok(Advance::Jump(-1)),
                Input::Toggle if !matches!(t.phase(), Phase::Loading | Phase::Finished) => {
                    let paused = !t.paused();
                    e.request(json!(["set_property", "pause", paused]))?;
                    if e.prop("pause")?.as_bool() != Some(paused) {
                        return Err("pause state not acknowledged".into());
                    }
                    t.set_paused(g, paused);
                }
                Input::Seek(step) => {
                    if let Some(to) = t.seek(step) {
                        e.request(json!(["seek", to as f64 / 1000.0, "absolute+exact"]))?;
                        seek_started = Some(Instant::now());
                    }
                }
                _ => (),
            }
        }
        while let Some(ev) = e.event() {
            match ev["event"].as_str() {
                Some("end-file") => {
                    if ev["reason"] == "eof" {
                        if rate == 0 || t.phase() == Phase::Loading {
                            return Err("backend ended before decoding audio".into());
                        }
                        return Ok(Advance::Eof);
                    } else if ev["reason"] == "error" {
                        return Err("unsupported or invalid local audio".into());
                    }
                }
                Some("file-loaded") if t.phase() == Phase::Loading => {
                    let dur = e.ms("duration")?;
                    if !t.open(g, dur) {
                        return Err("audio has no finite duration".into());
                    }
                    rate = e
                        .prop("audio-params/samplerate")?
                        .as_u64()
                        .filter(|x| *x > 0)
                        .ok_or("no decoded audio stream")?;
                    if let Some(point) = t.resume_point() {
                        t.set_paused(g, point.paused);
                        if point.position_ms > 0 {
                            let target = t
                                .seek(point.position_ms as i64)
                                .ok_or("resume seek refused")?;
                            e.request(json!(["seek", target as f64 / 1000.0, "absolute+exact"]))?;
                            seek_started = Some(Instant::now());
                        }
                    }
                    e.request(json!(["set_property", "pause", t.paused()]))?;
                }
                _ => (),
            }
        }
        if matches!(e._group.0.try_wait(), Ok(Some(_))) {
            return Err("audio backend exited unexpectedly".into());
        }
        if t.phase() == Phase::Loading && started.elapsed() > Duration::from_secs(6) {
            return Err("could not open track within deadline".into());
        }
        if t.phase() != Phase::Loading {
            if let Ok(p) = e.ms("time-pos") {
                t.observed(g, p)
                    .map_err(|_| "cannot checkpoint local session")?;
                observed_at = Instant::now();
            } else if observed_at.elapsed() > Duration::from_secs(4) {
                return Err("output stopped reporting media position".into());
            }
            if t.phase() == Phase::Seeking
                && seek_started
                    .is_some_and(|since: Instant| since.elapsed() > Duration::from_secs(3))
            {
                return Err("seek was not confirmed by output".into());
            }
            let label = match t.phase() {
                Phase::Playing => "Playing",
                Phase::Paused => "Paused",
                Phase::Seeking => "Seeking",
                _ => "Loading",
            };
            report(
                status,
                format!(
                    "{label} {}/{}: {} / {} ms; {} Hz",
                    t.index() + 1,
                    total,
                    t.position(),
                    t.duration(),
                    rate
                ),
            );
        }
        thread::sleep(Duration::from_millis(65));
    }
}
fn operator(
    mut t: ApplicationSessionV1,
    rx: Receiver<Input>,
    c: &AtomicBool,
    status: &Mutex<Option<String>>,
) {
    let total = t.count();
    let mut failures = 0usize;
    let mut last_error = String::new();
    loop {
        if c.load(Ordering::Acquire) {
            let _ = t.flush();
            return;
        }
        let g = t.generation();
        let resuming = t.resume_point().is_some();
        let result = t
            .media()
            .and_then(|path| Engine::start(&path, c))
            .and_then(|mut out| drive(&mut out, &mut t, &rx, c, status, total));
        match result {
            Ok(Advance::Cancelled) => {
                if t.flush().is_err() {
                    report(status, "Could not save confirmed playback position".into());
                }
                return;
            }
            Ok(Advance::Jump(step)) => {
                if !t.jump(step) {
                    break;
                }
            }
            Ok(Advance::Eof) if t.resume_point().is_some() => {
                report(
                    status,
                    "Saved playback was not confirmed; queue unchanged".into(),
                );
                return;
            }
            Ok(Advance::Eof) => {
                if !t.eof(g) {
                    break;
                }
            }
            Err(err) => {
                if c.load(Ordering::Acquire) {
                    if t.flush().is_err() {
                        report(status, "Could not save confirmed playback position".into());
                    }
                    return;
                }
                if matches!(
                    err.as_str(),
                    "mpv is not installed or cannot start"
                        | "mpv failed to initialize local output"
                        | "cannot create private IPC directory"
                ) {
                    report(status, format!("Playback unavailable: {err}"));
                    return;
                }
                if resuming || err == "cannot checkpoint local session" {
                    report(status, format!("Session stopped: {err}"));
                    return;
                }
                failures += 1;
                last_error = err;
                if !t.eof(g) {
                    break;
                }
            }
        }
    }
    if failures == 0 && t.mark_finished().is_err() {
        report(status, "Could not checkpoint completed session".into());
        return;
    }
    report(
        status,
        if failures == 0 {
            "Playback finished".into()
        } else {
            format!("Playback finished with {failures} errors: {last_error}")
        },
    );
}
