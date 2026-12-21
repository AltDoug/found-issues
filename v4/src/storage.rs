//! Keep ledger discovery and source checks in the same physical project.
//! Git worktrees have a boundary. Plain folders can read only their own file.
use reader::ledger;
use rustix::fs::{mkdirat, openat, statat, AtFlags, Mode, OFlags};
use rustix::io::Errno;
use std::fs::{File, TryLockError};
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const MAX: u64 = 32 * 1024 * 1024;

#[derive(PartialEq)]
pub enum Access {
    Read,
    Append,
    Create,
}

pub struct Ledger {
    pub base: PathBuf,
    pub file: Option<PathBuf>,
}

pub fn boundary(dir: &Path) -> io::Result<Option<&Path>> {
    for parent in dir.ancestors() {
        match parent.join(".git").symlink_metadata() {
            Ok(_) => return Ok(Some(parent)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
    }
    Ok(None)
}

impl Ledger {
    pub fn locate(start: &Path, writable: Option<&Path>) -> io::Result<Self> {
        let dir = start.canonicalize()?;
        let git = boundary(&dir)?;
        if writable.is_some() && git != writable {
            return Err(io::Error::other("checkout boundary changed"));
        }
        let root = git.unwrap_or(&dir);
        for base in dir.ancestors() {
            let file = ledger::in_dir(base)?;
            if file.is_some() || base == root {
                if writable.is_some() {
                    let path = file
                        .as_deref()
                        .and_then(|p| p.strip_prefix(base).ok())
                        .unwrap_or_else(|| Path::new("docs/found-issues.md"));
                    crate::project::check_index(base, path)?;
                }
                return Ok(Self {
                    base: base.to_owned(),
                    file,
                });
            }
        }
        Err(io::Error::other("cannot locate project"))
    }

    pub fn read(&self) -> io::Result<String> {
        self.read_up_to(MAX)
    }

    pub fn read_up_to(&self, limit: u64) -> io::Result<String> {
        let Some(path) = self.file.as_ref() else {
            return Ok(String::new());
        };
        let file = open(&self.base, path, Access::Read)?;
        file.try_lock_shared()?;
        contents(&file, limit)
    }

    pub fn append(&self) -> io::Result<File> {
        let file = match &self.file {
            Some(path) => open(&self.base, path, Access::Append)?,
            None => open(
                &self.base,
                &self.base.join("docs/found-issues.md"),
                Access::Create,
            )?,
        };
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(file),
                Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10))
                }
                Err(e) => return Err(e.into()),
            }
        }
    }
}

fn too_large() -> io::Error {
    io::Error::other("ledger too large for this preview (32 MiB limit)")
}

pub fn contents(file: &File, limit: u64) -> io::Result<String> {
    if file.metadata()?.len() > limit {
        return Err(too_large());
    }
    let mut data = String::new();
    file.take(limit + 1).read_to_string(&mut data)?;
    if data.len() as u64 > limit {
        return Err(too_large());
    }
    Ok(data)
}

// Walk one component at a time. A symlink swap between lookup and open
// must not redirect a read or append to another project.
pub fn open(root: &Path, path: &Path, access: Access) -> io::Result<File> {
    let rel = path
        .strip_prefix(root)
        .map_err(|_| io::Error::other("external path"))?;
    let mut dir = File::open(root)?;
    let safe = OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
    for part in rel
        .parent()
        .ok_or_else(|| io::Error::other("invalid path"))?
        .iter()
    {
        if part == ".." {
            return Err(io::Error::other("external path"));
        }
        if access == Access::Create {
            if let Err(e) = mkdirat(&dir, part, Mode::from_raw_mode(0o755)) {
                if e != Errno::EXIST {
                    return Err(e.into());
                }
            }
        }
        dir = openat(
            &dir,
            part,
            safe | OFlags::DIRECTORY | OFlags::RDONLY,
            Mode::empty(),
        )?
        .into();
        if !matches!(
            statat(&dir, ".git", AtFlags::SYMLINK_NOFOLLOW),
            Err(Errno::NOENT)
        ) {
            return Err(io::Error::other("refusing to cross a nested checkout"));
        }
    }
    let name = rel
        .file_name()
        .ok_or_else(|| io::Error::other("invalid filename"))?;
    let append = access != Access::Read;
    let flags = safe
        | if append {
            OFlags::RDWR | OFlags::APPEND
        } else {
            OFlags::RDONLY
        };
    let existing = || openat(&dir, name, flags, Mode::empty());
    let file: File = if access == Access::Create {
        // Racing first writers on macOS can see ENOENT from O_CREAT.
        // Elect one creator, then open the winner without creating again.
        match openat(
            &dir,
            name,
            flags | OFlags::CREATE | OFlags::EXCL,
            Mode::from_raw_mode(0o644),
        ) {
            Err(Errno::EXIST | Errno::NOENT) => existing(),
            result => result,
        }
    } else {
        existing()
    }?
    .into();
    let meta = file.metadata()?;
    if !meta.is_file() || meta.nlink() != 1 || (append && meta.permissions().readonly()) {
        return Err(io::Error::other(
            "expected a regular file with a single link",
        ));
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn a_second_creator_joins_the_winner_but_never_resurrects_a_removed_file() {
        let dir = std::env::temp_dir().join(format!("found-issues-race-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("found-issues.md");
        let mut first = open(&dir, &path, Access::Create).unwrap();
        first.write_all(b"first\n").unwrap();
        let mut second = open(&dir, &path, Access::Create).unwrap();
        second.write_all(b"second\n").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"first\nsecond\n");
        std::fs::remove_file(&path).unwrap();
        assert_eq!(
            open(&dir, &path, Access::Append).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        std::fs::remove_dir(&dir).unwrap();
    }
}
