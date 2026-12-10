//! Reversible movement of validated private snapshots. No media, source playlists or Room DB are touched.
use super::{app_session, invalid, Index, Library};
use std::{fs, io, path::Path};
const TRASH: &str = "archived-snapshots-v1";
fn exists(p: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(p) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}
impl Library {
    pub(super) fn catalog_writer(&self) -> io::Result<fs::File> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            match app_session::lease(&self.root, "catalog-writer-v1.lock") {
                Ok(f) => return Ok(f),
                Err(e)
                    if (e.kind() == io::ErrorKind::WouldBlock
                        || cfg!(windows) && e.raw_os_error() == Some(32))
                        && std::time::Instant::now() < deadline =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(15))
                }
                Err(e) => return Err(e),
            }
        }
    }
    fn archive_dir(&self, create: bool) -> io::Result<Option<Self>> {
        let p = self.root.join(TRASH);
        if !exists(&p)? {
            if !create {
                return Ok(None);
            }
            let mut b = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                b.mode(0o700);
            }
            b.create(&p)?;
        }
        Ok(Some(Self::open_existing(p)?))
    }
    pub(super) fn archived_contains(&self, id: &str) -> io::Result<bool> {
        match self.archive_dir(false)? {
            Some(a) => exists(&a.path(id)?),
            None => Ok(false),
        }
    }
    pub fn archived(&self) -> io::Result<Index> {
        match self.archive_dir(false)? {
            Some(a) => a.list(),
            None => Ok(Index::default()),
        }
    }
    pub fn archive(&self, id: &str) -> io::Result<()> {
        self.move_snapshot(id, false)
    }
    pub fn restore_archived(&self, id: &str) -> io::Result<()> {
        self.move_snapshot(id, true)
    }
    fn move_snapshot(&self, id: &str, restore: bool) -> io::Result<()> {
        self.path(id)?;
        let _editor = self.catalog_writer()?;
        // Never move a snapshot while an original or standalone player owns this private profile.
        let _player = app_session::lease(&self.root, "player-session.lock")?;
        if !restore {
            self.load(id)?;
        }
        let trash = self
            .archive_dir(!restore)?
            .ok_or_else(|| invalid("no archived playlists"))?;
        let (from, to) = if restore {
            trash.load(id)?;
            (&trash, self)
        } else {
            (self, &trash)
        };
        let src = from.path(id)?;
        let dst = to.path(id)?;
        if exists(&dst)? {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "destination snapshot already exists",
            ));
        }
        #[cfg(any(target_os = "linux", target_os = "android", target_vendor = "apple"))]
        rustix::fs::renameat_with(
            rustix::fs::CWD,
            &src,
            rustix::fs::CWD,
            &dst,
            rustix::fs::RenameFlags::NOREPLACE,
        )?;
        #[cfg(windows)]
        kakalist_windows_files::rename_exclusive(&src, &dst)?;
        #[cfg(not(any(
            windows,
            target_os = "linux",
            target_os = "android",
            target_vendor = "apple"
        )))]
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "exclusive rename unavailable",
        ));
        // Same private filesystem; no copy/remove fallback across mounts or when permissions refuse the move.
        #[cfg(unix)]
        {
            fs::File::open(&from.root)?.sync_all()?;
            fs::File::open(&to.root)?.sync_all()?;
        }
        Ok(())
    }
}
