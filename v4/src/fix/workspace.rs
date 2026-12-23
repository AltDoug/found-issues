//! Use the same approved parent directory across every verification stage.
use crate::storage;
use rustix::fs::{mkdirat, open, openat, Mode, OFlags};
use rustix::io::Errno;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

const DIRECTORY: OFlags = OFlags::DIRECTORY
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);
const PRIVATE: &str = "Cannot create a private copy. Use --scratch with an existing writable directory you own (0700) outside Git.";
const CHANGED: &str =
    "The approved --scratch directory changed. Review its location and permissions.";

pub(crate) struct Scratch(pub PathBuf, pub File);

pub(super) fn same_file(handle: &File, path: &Path) -> io::Result<()> {
    let a = handle.metadata()?;
    let b = path.symlink_metadata()?;
    if (a.dev(), a.ino()) != (b.dev(), b.ino()) {
        return Err(io::Error::other(CHANGED));
    }
    Ok(())
}

pub(crate) struct Workspace {
    pub path: PathBuf,
    pub handle: File,
    requested: Option<PathBuf>,
    /// Starts the name of every private copy. A process left over from one test
    /// must never find a later copy under a name it already knows.
    pub prefix: String,
    next: AtomicUsize,
}

fn unique() -> io::Result<String> {
    let mut bytes = [0; 8];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(format!("found-issues-{:016x}-", u64::from_ne_bytes(bytes)))
}

impl Workspace {
    pub fn pin(dir: Option<&Path>) -> Result<Self, &'static str> {
        // A trailing slash or /. makes lstat follow a final directory link.
        // Keep .. intact for the filesystem to resolve when pinning the path.
        let requested = dir.map(|p| p.components().collect::<PathBuf>());
        let path = requested
            .clone()
            .unwrap_or_else(std::env::temp_dir)
            .canonicalize()
            .map_err(|_| PRIVATE)?;
        let handle = File::from(open(&path, DIRECTORY, Mode::empty()).map_err(|_| PRIVATE)?);
        let workspace = Self {
            path,
            handle,
            requested,
            prefix: unique().map_err(|_| PRIVATE)?,
            next: AtomicUsize::new(0),
        };
        workspace.check().map_err(|_| PRIVATE)?;
        Ok(workspace)
    }

    fn check(&self) -> io::Result<()> {
        same_file(&self.handle, &self.path)?;
        if let Some(alias) = &self.requested {
            same_file(&self.handle, alias)?;
            let info = self.handle.metadata()?;
            if info.uid() != rustix::process::geteuid().as_raw() || info.mode() & 0o7777 != 0o700 {
                return Err(io::Error::other(CHANGED));
            }
        }
        if storage::boundary(&self.path)?.is_some() {
            return Err(io::Error::other(CHANGED));
        }
        // A bare or separate Git directory has no enclosing .git marker.
        for dir in self.path.ancestors() {
            if dir.join("HEAD").try_exists()?
                && (dir.join("objects").try_exists()? || dir.join("commondir").try_exists()?)
            {
                return Err(io::Error::other(CHANGED));
            }
        }
        Ok(())
    }

    pub fn unchanged(&self) -> Result<(), &'static str> {
        self.check().map_err(|_| CHANGED)
    }

    pub fn create(&self) -> Result<Scratch, &'static str> {
        self.unchanged()?;
        for _ in 0..64 {
            let index = self.next.fetch_add(1, Ordering::Relaxed);
            let name = format!("{}{index}", self.prefix);
            match mkdirat(&self.handle, &name, Mode::from_raw_mode(0o700)) {
                Ok(()) => {
                    let child = openat(&self.handle, &name, DIRECTORY, Mode::empty())
                        .map_err(|_| PRIVATE)?;
                    let tmp = Scratch(self.path.join(name), child.into());
                    same_file(&tmp.1, &tmp.0).map_err(|_| CHANGED)?;
                    return Ok(tmp);
                }
                Err(Errno::EXIST) => (),
                Err(_) => return Err(PRIVATE),
            }
        }
        Err(PRIVATE)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if same_file(&self.1, &self.0).is_ok() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}
