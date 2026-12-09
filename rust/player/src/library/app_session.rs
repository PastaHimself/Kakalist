//! Version-1 Rust application session. Hosts deliver backend observations; this owns state, queue and durable cursor.
use super::{checked_file, invalid, staging, valid_id, Library};
use crate::{
    playback::{LocalMedia, PathScope},
    transport::{Phase, Transport},
};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const FILE: &str = "player-session-v1";
const LEN: usize = 8 + 64 + 32 + 4 + 4 + 8 + 8 + 1;
#[derive(Clone, Debug, PartialEq, Eq)]
struct Cursor {
    id: String,
    hash: [u8; 32],
    count: u32,
    index: u32,
    pos: u64,
    dur: u64,
    flags: u8,
}
impl Cursor {
    fn read(p: &Path) -> io::Result<Self> {
        let mut b = [0; LEN];
        let mut f = checked_file(p)?;
        if f.metadata()?.len() != (LEN + 32) as u64 {
            return Err(invalid("unknown/truncated session"));
        }
        f.read_exact(&mut b)?;
        let mut digest = [0; 32];
        f.read_exact(&mut digest)?;
        if digest != <[u8; 32]>::from(Sha256::digest(b)) {
            return Err(invalid("damaged session checksum"));
        }
        if &b[0..8] != b"KKSESS01" {
            return Err(invalid("unsupported session version"));
        }
        let id = std::str::from_utf8(&b[8..72])
            .ok()
            .filter(|s| valid_id(s))
            .ok_or_else(|| invalid("invalid session id"))?
            .to_owned();
        let x = Self {
            id,
            hash: b[72..104].try_into().unwrap(),
            count: u32::from_be_bytes(b[104..108].try_into().unwrap()),
            index: u32::from_be_bytes(b[108..112].try_into().unwrap()),
            pos: u64::from_be_bytes(b[112..120].try_into().unwrap()),
            dur: u64::from_be_bytes(b[120..128].try_into().unwrap()),
            flags: b[128],
        };
        if x.count == 0
            || x.count > 10000
            || x.index >= x.count
            || x.pos > x.dur
            || x.dur == 0
            || x.dur > (i64::MAX as u64)
            || x.flags > 2
        {
            return Err(invalid("invalid saved playback state"));
        }
        Ok(x)
    }
    fn write(&self, dir: &Path) -> io::Result<()> {
        let (tmp, mut out) = staging(dir)?;
        let mut payload = Vec::with_capacity(LEN);
        payload.write_all(b"KKSESS01")?;
        payload.write_all(self.id.as_bytes())?;
        payload.write_all(&self.hash)?;
        for x in [self.count, self.index] {
            payload.write_all(&x.to_be_bytes())?
        }
        for x in [self.pos, self.dur] {
            payload.write_all(&x.to_be_bytes())?
        }
        payload.write_all(&[self.flags])?;
        out.write_all(&payload)?;
        out.write_all(&Sha256::digest(&payload))?;
        out.sync_all()?;
        drop(out);
        fs::rename(&tmp.0, dir.join(FILE))?;
        #[cfg(unix)]
        File::open(dir)?.sync_all()?;
        Ok(())
    }
}
fn lock(dir: &Path) -> io::Result<File> {
    let p = dir.join("player-session.lock");
    if p.try_exists()? {
        let _ = checked_file(&p)?;
    }
    let mut op = OpenOptions::new();
    op.create(true).truncate(false).read(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        op.mode(0o600)
            .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        op.share_mode(0);
    }
    let f = op.open(p)?;
    #[cfg(unix)]
    rustix::fs::flock(&f, rustix::fs::FlockOperation::NonBlockingLockExclusive).map_err(|_| {
        io::Error::new(
            io::ErrorKind::WouldBlock,
            "another player owns this profile",
        )
    })?;
    Ok(f)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResumePoint {
    pub position_ms: u64,
    pub duration_ms: u64,
    pub paused: bool,
}
pub struct ApplicationSessionV1 {
    _lease: File,
    root: PathBuf,
    base: LocalMedia,
    refs: Vec<String>,
    id: String,
    hash: [u8; 32],
    transport: Transport,
    resume: Option<ResumePoint>,
    confirmed: Option<Cursor>,
    written: Option<Cursor>,
    last_sync: Option<Instant>,
}
impl ApplicationSessionV1 {
    pub fn start(lib: &Library, id: &str, index: usize) -> io::Result<Self> {
        Self::make(lib, Some((id, index)))
    }
    pub fn restore(lib: &Library) -> io::Result<Self> {
        Self::make(lib, None)
    }
    fn make(lib: &Library, start: Option<(&str, usize)>) -> io::Result<Self> {
        let root = lib.root.clone();
        let lease = lock(&root)?;
        let old = match Cursor::read(&root.join(FILE)) {
            Ok(x) => Some(x),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let (id, index) = match start {
            Some(s) => s,
            None => {
                let o = old.as_ref().ok_or_else(|| invalid("no saved session"))?;
                if o.flags == 2 {
                    return Err(invalid("session already finished"));
                }
                (o.id.as_str(), o.index as usize)
            }
        };
        let (entry, list) = lib.load(id)?;
        let mut sha = Sha256::new();
        list.write(&mut sha)?;
        let hash: [u8; 32] = sha.finalize().into();
        let refs: Vec<String> = list
            .tracks()
            .iter()
            .map(|t| t.reference().to_owned())
            .collect();
        if refs.is_empty() || refs.len() > 10000 {
            return Err(invalid("unsupported session size"));
        }
        let transport =
            Transport::new(refs.len(), index).ok_or_else(|| invalid("invalid track occurrence"))?;
        let base = LocalMedia::new(&entry.source, PathScope::PlaylistDirectory)?;
        let resume = if start.is_none() {
            let o = old.as_ref().unwrap();
            if o.hash != hash || o.count as usize != refs.len() {
                return Err(invalid("playlist changed; choose a track to start again"));
            }
            base.resolve(&refs[index])
                .map_err(|_| invalid("saved track unavailable; no later track was played"))?;
            Some(ResumePoint {
                position_ms: o.pos,
                duration_ms: o.dur,
                paused: o.flags == 1,
            })
        } else {
            None
        };
        Ok(Self {
            _lease: lease,
            root,
            base,
            refs,
            id: id.to_owned(),
            hash,
            transport,
            resume,
            confirmed: None,
            written: old,
            last_sync: None,
        })
    }
    pub fn fingerprint(&self) -> String {
        use std::fmt::Write as _;
        let mut text = String::with_capacity(64);
        for n in self.hash {
            write!(text, "{n:02x}").expect("String is infallible")
        }
        text
    }
    pub fn playlist_id(&self) -> &str {
        &self.id
    }
    pub fn index(&self) -> usize {
        self.transport.index()
    }
    pub fn generation(&self) -> u64 {
        self.transport.generation()
    }
    pub fn count(&self) -> usize {
        self.refs.len()
    }
    pub fn phase(&self) -> Phase {
        self.transport.phase()
    }
    pub fn paused(&self) -> bool {
        self.transport.paused()
    }
    pub fn position(&self) -> u64 {
        self.transport.position()
    }
    pub fn duration(&self) -> u64 {
        self.transport.duration()
    }
    pub fn media_at(&self, n: usize) -> Result<PathBuf, String> {
        self.base
            .resolve(self.refs.get(n).ok_or("invalid occurrence")?)
    }
    pub fn media(&self) -> Result<PathBuf, String> {
        self.base.resolve(&self.refs[self.index()])
    }
    pub fn resume_point(&self) -> Option<ResumePoint> {
        self.resume
    }
    pub fn open(&mut self, g: u64, dur: u64) -> bool {
        if self
            .resume
            .is_some_and(|r| r.duration_ms.abs_diff(dur) > 400)
        {
            return false;
        }
        self.transport.open(g, dur)
    }
    pub fn set_paused(&mut self, g: u64, paused: bool) {
        self.transport.set_paused(g, paused);
    }
    pub fn seek(&mut self, delta: i64) -> Option<u64> {
        self.transport.seek(delta)
    }
    pub fn observed(&mut self, g: u64, pos: u64) -> io::Result<()> {
        if g != self.generation() {
            return Ok(());
        }
        self.transport.observed(g, pos);
        if !matches!(self.phase(), Phase::Playing | Phase::Paused) {
            return Ok(());
        }
        if let Some(r) = self.resume {
            if self.position().abs_diff(r.position_ms) > 400 {
                return Ok(());
            }
            self.resume = None;
        }
        self.confirmed = Some(Cursor {
            id: self.id.clone(),
            hash: self.hash,
            count: self.count() as u32,
            index: self.index() as u32,
            pos: self.position(),
            dur: self.duration(),
            flags: u8::from(self.paused()),
        });
        let significant = self
            .written
            .as_ref()
            .zip(self.confirmed.as_ref())
            .is_none_or(|(a, b)| {
                a.index != b.index || a.flags != b.flags || a.id != b.id || a.hash != b.hash
            });
        if significant
            || self
                .last_sync
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
        {
            self.flush()?;
        }
        Ok(())
    }
    pub fn flush(&mut self) -> io::Result<()> {
        if let Some(c) = &self.confirmed {
            if self.written.as_ref() != Some(c) {
                c.write(&self.root)?;
                self.written = Some(c.clone());
            }
            self.last_sync = Some(Instant::now());
        }
        Ok(())
    }
    pub fn jump(&mut self, step: i32) -> bool {
        self.resume = None;
        self.transport.jump(step)
    }
    pub fn eof(&mut self, g: u64) -> bool {
        self.transport.eof(g)
    }
    pub fn mark_finished(&mut self) -> io::Result<()> {
        if let Some(c) = self.confirmed.as_mut() {
            c.flags = 2;
        }
        self.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    struct Fixture(PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let p = std::env::temp_dir().join(format!(
                "kk-session-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let mut b = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                b.mode(0o700);
            }
            b.create(&p).unwrap();
            Self(p)
        }
        fn library(&self) -> (Library, String) {
            for n in ["a.wav", "b.wav"] {
                fs::write(self.0.join(n), b"fixture").unwrap();
            }
            let src = self.0.join("q.m3u");
            fs::write(&src, b"#EXTM3U\na.wav\nb.wav\na.wav\n").unwrap();
            let lib = Library::open(self.0.join("lib")).unwrap();
            let id = lib.import(&src).unwrap().entry.id;
            (lib, id)
        }
    }
    #[test]
    fn durable_observations_preserve_duplicate_and_ignore_unconfirmed_intent() {
        let f = Fixture::new();
        let (lib, id) = f.library();
        let mut s = ApplicationSessionV1::start(&lib, &id, 2).unwrap();
        assert!(ApplicationSessionV1::restore(&lib).is_err());
        let g = s.generation();
        assert!(s.open(g, 10000));
        s.observed(g, 2450).unwrap();
        s.set_paused(g, true);
        s.observed(g, 2450).unwrap();
        assert_eq!(s.seek(5000), Some(7450));
        s.observed(g + 1, 7450).unwrap();
        s.observed(g, 2500).unwrap();
        s.flush().unwrap();
        drop(s);
        fs::remove_file(f.0.join("q.m3u")).unwrap();
        let mut s = ApplicationSessionV1::restore(&lib).unwrap();
        assert_eq!((s.count(), s.index()), (3, 2));
        assert_eq!(
            s.resume_point(),
            Some(ResumePoint {
                position_ms: 2450,
                duration_ms: 10000,
                paused: true
            })
        );
        assert!(!s.open(s.generation(), 4000));
        assert!(s.open(s.generation(), 10000));
        s.observed(s.generation(), 0).unwrap();
        assert!(s.resume_point().is_some());
        s.set_paused(s.generation(), true);
        s.observed(s.generation(), 2450).unwrap();
        assert!(s.resume_point().is_none());
        assert!(!s.eof(s.generation()));
        s.mark_finished().unwrap();
        drop(s);
        assert!(ApplicationSessionV1::restore(&lib).is_err());
        assert!(ApplicationSessionV1::start(&lib, &id, 2).is_ok());
    }
    #[test]
    fn rejects_corrupt_changed_or_unavailable_snapshot_without_overwriting() {
        let f = Fixture::new();
        let (lib, id) = f.library();
        let mut s = ApplicationSessionV1::start(&lib, &id, 2).unwrap();
        s.open(1, 10000);
        s.observed(1, 1250).unwrap();
        drop(s);
        let checkpoint = lib.root.join(FILE);
        let intact = fs::read(&checkpoint).unwrap();
        assert_eq!(intact.len(), LEN + 32);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&checkpoint).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        fs::remove_file(f.0.join("a.wav")).unwrap();
        assert!(ApplicationSessionV1::restore(&lib).is_err());
        fs::write(f.0.join("a.wav"), b"fixture").unwrap();
        fs::write(f.0.join("q.m3u"), b"b.wav\na.wav\na.wav\n").unwrap();
        lib.import(&f.0.join("q.m3u")).unwrap();
        assert!(ApplicationSessionV1::restore(&lib).is_err());
        assert_eq!(fs::read(&checkpoint).unwrap(), intact);
        for bad in [
            intact[..LEN].to_vec(),
            {
                let mut b = intact.clone();
                b[112] ^= 2;
                b
            },
            {
                let mut b = intact.clone();
                b.push(0);
                b
            },
        ] {
            fs::write(&checkpoint, &bad).unwrap();
            assert!(ApplicationSessionV1::start(&lib, &id, 0).is_err());
            assert_eq!(fs::read(&checkpoint).unwrap(), bad);
        }
    }
}
