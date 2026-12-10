//! Private versioned snapshots; the original playlist and the legacy Room database are never written.
pub mod app_session;
mod archive;
pub mod session_host;
use crate::playlist::{Playlist, MAX_CHARACTERS, MAX_TRACKS};
use sha2::{Digest, Sha256};
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const MAGIC: &[u8; 8] = b"KAKALIB\0";

const MAX_PATH: u32 = 64 * 1024;
const COUNT_AT: u64 = 12;
const EXT: &str = "kkl";
fn invalid(s: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s)
}
fn default_dir() -> io::Result<PathBuf> {
    let var = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    if let Some(v) = std::env::var_os("KAKALIST_LIBRARY_DIR") {
        let p = PathBuf::from(v);
        if !p.is_absolute() {
            return Err(invalid(
                "KAKALIST_LIBRARY_DIR must be an absolute private directory",
            ));
        }
        return Ok(p);
    }
    #[cfg(target_os = "windows")]
    let base = var("LOCALAPPDATA");
    #[cfg(target_os = "macos")]
    let base = var("HOME").map(|h| h.join("Library/Application Support"));
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let base = var("XDG_DATA_HOME").or_else(|| var("HOME").map(|h| h.join(".local/share")));
    Ok(base
        .ok_or_else(|| {
            invalid("cannot determine private data directory; set KAKALIST_LIBRARY_DIR")
        })?
        .join("kakalist-rust"))
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub source: PathBuf,
    pub tracks: usize,
    version: u32,
}
impl Entry {
    pub fn name(&self) -> String {
        self.source
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
}
#[derive(Default)]
pub struct Index {
    pub entries: Vec<Entry>,
    pub warnings: Vec<String>,
}
pub struct Import {
    pub entry: Entry,
    pub replaced: bool,
}
pub struct Library {
    root: PathBuf,
}
impl fmt::Debug for Library {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Library").finish_non_exhaustive()
    }
}

fn id_for(source: &str) -> String {
    format!("{:x}", Sha256::digest(source.as_bytes()))
}
fn valid_id(id: &str) -> bool {
    id.len() == 64
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn source_location(path: &Path) -> io::Result<PathBuf> {
    let name = path
        .file_name()
        .ok_or_else(|| invalid("playlist has no filename"))?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    Ok(parent.canonicalize()?.join(name))
}
fn checked_file(path: &Path) -> io::Result<File> {
    let m = fs::symlink_metadata(path)?;
    if !m.is_file() {
        return Err(invalid("snapshot must be a regular, non-symlink file"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if m.permissions().mode() & 0o077 != 0 {
            return Err(invalid("snapshot grants access to other users"));
        }
    }
    File::open(path)
}
fn header(file: &mut File, id: &str) -> io::Result<Entry> {
    let mut magic = [0; 8];
    file.read_exact(&mut magic)?;
    if &magic != MAGIC {
        return Err(invalid("snapshot marker not recognized"));
    }
    fn word(f: &mut File) -> io::Result<u32> {
        let mut a = [0; 4];
        f.read_exact(&mut a)?;
        Ok(u32::from_be_bytes(a))
    }
    let version = word(file)?;
    if !matches!(version, 1 | 2) {
        return Err(invalid(
            "unsupported snapshot version; data was not changed",
        ));
    }
    let tracks = word(file)? as usize;
    let length = word(file)?;
    if tracks > MAX_TRACKS || length == 0 || length > MAX_PATH {
        return Err(invalid("invalid snapshot header"));
    }
    let mut p = vec![0; length as usize];
    file.read_exact(&mut p)?;
    let s = String::from_utf8(p).map_err(|_| invalid("invalid snapshot source encoding"))?;
    let source = PathBuf::from(&s);
    if !source.is_absolute() || s.contains('\0') || id_for(&s) != id {
        return Err(invalid("snapshot source does not match its identity"));
    }
    if version == 2 {
        let mut marker = [0; 8];
        file.read_exact(&mut marker)?;
        if &marker != b"KKTABLE1" || !(1..=512).contains(&tracks) {
            return Err(invalid("invalid mapped snapshot"));
        }
    }
    Ok(Entry {
        version,
        id: id.to_owned(),
        source,
        tracks,
    })
}
struct Temporary(PathBuf);
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn staging(dir: &Path) -> io::Result<(Temporary, File)> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    loop {
        let path = dir.join(format!(
            ".import-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut options = OpenOptions::new();
        options.create_new(true).read(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&path) {
            Ok(f) => return Ok((Temporary(path), f)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
}
impl Library {
    #[cfg(feature = "room-library")]
    pub(crate) fn directory(&self) -> &Path {
        &self.root
    }
    pub fn open_default() -> io::Result<Self> {
        Self::open(default_dir()?)
    }
    pub fn open(root: PathBuf) -> io::Result<Self> {
        let mut dirs = fs::DirBuilder::new();
        dirs.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            dirs.mode(0o700);
        }
        dirs.create(&root)?;
        Self::open_existing(root)
    }
    /// Browsing never creates a profile. Applies the exact same ownership and symlink checks.
    pub fn open_existing(root: PathBuf) -> io::Result<Self> {
        let m = fs::symlink_metadata(&root)?;
        if !m.is_dir() {
            return Err(invalid("library must be a directory, not a symlink"));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if m.permissions().mode() & 0o077 != 0 {
                return Err(invalid(
                    "library directory is not private (expected owner-only permissions)",
                ));
            }
        }
        Ok(Self { root })
    }
    fn path(&self, id: &str) -> io::Result<PathBuf> {
        if !valid_id(id) {
            return Err(invalid("invalid library ID"));
        }
        Ok(self.root.join(format!("{id}.{EXT}")))
    }
    pub fn list(&self) -> io::Result<Index> {
        self.list_bounded(usize::MAX)
    }
    pub(crate) fn list_bounded(&self, limit: usize) -> io::Result<Index> {
        let mut result = Index::default();
        for (n, next) in fs::read_dir(&self.root)?.enumerate() {
            if n >= limit {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "too many library entries",
                ));
            }
            let path = next?.path();
            if path.extension().and_then(|s| s.to_str()) != Some(EXT) {
                continue;
            }
            let id = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            match checked_file(&path).and_then(|mut f| header(&mut f, id)) {
                Ok(e) => result.entries.push(e),
                Err(e) => result.warnings.push(format!(
                    "{}: {e}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                )),
            }
        }
        result
            .entries
            .sort_by_cached_key(|e| (e.name(), e.source.clone()));
        Ok(result)
    }
    pub fn load(&self, id: &str) -> io::Result<(Entry, Playlist)> {
        let mut f = checked_file(&self.path(id)?)?;
        let e = header(&mut f, id)?;
        let list = if e.version == 2 {
            crate::table::read_tracks(f, e.tracks)?
        } else {
            Playlist::read(f)?
        };
        if list.tracks().len() != e.tracks {
            return Err(invalid("snapshot track count mismatch"));
        }
        Ok((e, list))
    }
    /// User-facing offline views share one scoped, bounded M3U import operation.
    pub fn import_offline_m3u(&self, path: &Path) -> io::Result<Import> {
        if !path.is_absolute()
            || !path
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("m3u") || e.eq_ignore_ascii_case("m3u8"))
            || !fs::symlink_metadata(path)?.is_file()
        {
            return Err(invalid("choose a local non-symlink M3U file"));
        }
        self.import_with_count(path, 1..=512)
    }
    pub fn import(&self, path: &Path) -> io::Result<Import> {
        self.import_with_count(path, 0..=crate::playlist::MAX_TRACKS)
    }
    pub(crate) fn import_with_count(
        &self,
        path: &Path,
        allowed: std::ops::RangeInclusive<usize>,
    ) -> io::Result<Import> {
        if crate::table::is_table(path) {
            return Err(invalid("CSV/TSV requires explicit column mapping"));
        }
        self.store(path, 1, |source, out| {
            let input = File::open(source)?;
            let payload = out.stream_position()?;
            let max = (MAX_CHARACTERS * 4 + 4) as u64;
            if io::copy(&mut input.take(max + 1), out)? > max {
                return Err(invalid("playlist exceeds size limit"));
            }
            out.seek(SeekFrom::Start(payload))?;
            let n = Playlist::read(out)?.tracks().len();
            if !allowed.contains(&n) {
                return Err(invalid("playlist count outside this view's limit"));
            }
            Ok(n)
        })
    }
    pub fn import_table(
        &self,
        path: &Path,
        hash: &str,
        map: crate::table::Mapping,
    ) -> io::Result<Import> {
        self.store(path, 2, |source, out| {
            let tracks = crate::table::mapped(source, hash, &map)?;
            out.write_all(b"KKTABLE1")?;
            crate::table::write_tracks(&tracks, out)?;
            Ok(tracks.len())
        })
    }
    fn store(
        &self,
        path: &Path,
        version: u32,
        write: impl FnOnce(&Path, &mut File) -> io::Result<usize>,
    ) -> io::Result<Import> {
        let source = source_location(path)?;
        let s = source
            .to_str()
            .ok_or_else(|| invalid("playlist filename is not UTF-8"))?;
        if s.len() > MAX_PATH as usize {
            return Err(invalid("playlist path too long"));
        }
        let id = id_for(s);
        let _writer = self.catalog_writer()?;
        if self.archived_contains(&id)? {
            return Err(invalid(
                "restore the archived playlist before reimporting its source",
            ));
        }
        let dest = self.path(&id)?;
        let replaced = match checked_file(&dest) {
            Ok(mut f) => {
                if header(&mut f, &id)?.source != source {
                    return Err(invalid("existing snapshot belongs to a different source"));
                }
                true
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => false,
            Err(e) => return Err(e),
        };
        if !fs::metadata(&source)?.is_file() {
            return Err(invalid("source playlist must be a regular file"));
        }
        let (temp, mut out) = staging(&self.root)?;
        out.write_all(MAGIC)?;
        out.write_all(&version.to_be_bytes())?;
        out.write_all(&0u32.to_be_bytes())?;
        out.write_all(&(s.len() as u32).to_be_bytes())?;
        out.write_all(s.as_bytes())?;
        let tracks = write(&source, &mut out)?;
        out.seek(SeekFrom::Start(COUNT_AT))?;
        out.write_all(&(tracks as u32).to_be_bytes())?;
        out.sync_all()?;
        drop(out);
        fs::rename(&temp.0, &dest)?;
        #[cfg(unix)]
        File::open(&self.root)?.sync_all()?;
        Ok(Import {
            entry: Entry {
                id,
                source,
                tracks,
                version,
            },
            replaced,
        })
    }
}
