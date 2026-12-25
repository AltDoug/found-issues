//! The only place that writes a file. A change is worked out under a lock,
//! written beside the original and swapped in with one rename. Whoever reads
//! the file sees the old text or the new one, never half of it.
use same_file::Handle;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};

const MAX: u64 = 32 * 1024 * 1024;
const PATIENCE: Duration = Duration::from_secs(5);
/// Many agents can write at once on a busy computer. Waiting beats losing.
const TURN: Duration = Duration::from_secs(20);
const PAUSE: Duration = Duration::from_millis(10);

fn problem(path: &Path, what: &str) -> io::Error {
    io::Error::other(format!("{}: {what}", path.display()))
}

// Windows refuses access for a moment while another program has the file.
fn busy(error: &io::Error) -> bool {
    cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32 | 33))
}

fn patient<T>(mut attempt: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let deadline = Instant::now() + PATIENCE;
    loop {
        match attempt() {
            Err(e) if busy(&e) && Instant::now() < deadline => sleep(PAUSE),
            result => return result,
        }
    }
}

/// Never follow a link. A project could point its list at a private file.
fn regular(path: &Path) -> io::Result<fs::Metadata> {
    let meta = path.symlink_metadata()?;
    if !meta.is_file() {
        return Err(problem(
            path,
            "expected a normal file, not a link or folder",
        ));
    }
    if meta.len() > MAX {
        return Err(problem(path, "larger than 32 MiB"));
    }
    Ok(meta)
}

fn contents(path: &Path, file: &File) -> io::Result<String> {
    let mut bytes = Vec::new();
    file.take(MAX + 1).read_to_end(&mut bytes)?;
    String::from_utf8(bytes).map_err(|_| problem(path, "not UTF-8 text"))
}

/// A missing file is an empty one.
pub fn read(path: &Path) -> io::Result<String> {
    let result = patient(|| {
        regular(path)?;
        contents(path, &File::open(path)?)
    });
    match result {
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(String::new())
        }
        result => result,
    }
}

fn no_locks(error: &io::Error) -> bool {
    // "No locks available" has no name of its own here. Linux 37, Mac 77.
    let code = if cfg!(target_os = "macos") { 77 } else { 37 };
    error.kind() == io::ErrorKind::Unsupported || (cfg!(unix) && error.raw_os_error() == Some(code))
}

/// Lock the file that has this name now. While we waited, another command may
/// have swapped in a new file. Its lock counts then, not the one we hold.
fn lock(path: &Path, first: &str) -> io::Result<Handle> {
    let deadline = Instant::now() + TURN;
    loop {
        let file = match patient(|| {
            regular(path)?;
            // Some network folders lock only what is open for writing.
            match OpenOptions::new().read(true).write(true).open(path) {
                Err(e) if e.kind() == io::ErrorKind::PermissionDenied && !busy(&e) => {
                    File::open(path)
                }
                file => file,
            }
        }) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                create(path, first)?;
                continue;
            }
            file => Handle::from_file(file?)?,
        };
        match file.as_file().try_lock() {
            Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                sleep(PAUSE);
                continue;
            }
            Err(TryLockError::WouldBlock) => {
                return Err(problem(path, "another command is using it, try again"))
            }
            // Some network folders have no locks. A single user still gets
            // the safe swap there.
            Err(TryLockError::Error(e)) if no_locks(&e) => return Ok(file),
            Err(TryLockError::Error(e)) => return Err(e),
            Ok(()) => (),
        }
        if Handle::from_path(path).is_ok_and(|named| named == file) {
            return Ok(file);
        }
    }
}

fn create(path: &Path, first: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    // Two first writers can meet here. The loser uses the winner's file.
    let made = || {
        let spare = spare(path);
        // Whatever has this name already, also a link, belongs to somebody else.
        let mut file = File::create_new(&spare)?;
        let made = file.write_all(first.as_bytes());
        drop(file);
        let made = made.and_then(|()| fs::hard_link(&spare, path));
        let _ = fs::remove_file(&spare);
        made
    };
    match made() {
        // No spare file, or no hard links here, for example on a USB stick.
        Err(_) => match OpenOptions::new().write(true).create_new(true).open(path) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
            file => file?.write_all(first.as_bytes()),
        },
        Ok(()) => Ok(()),
    }
}

fn spare(path: &Path) -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let n = COUNT.fetch_add(1, Ordering::Relaxed);
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!(".{name}.{}-{n}.tmp", std::process::id()))
}

/// A command that was stopped in the middle leaves its spare file behind.
fn tidy(path: &Path) {
    let start = format!(
        ".{}.",
        path.file_name().unwrap_or_default().to_string_lossy()
    );
    let old = |file: &fs::DirEntry| {
        let time = file.metadata().and_then(|meta| meta.modified()).ok();
        time.and_then(|time| time.elapsed().ok())
            .is_some_and(|age| age > Duration::from_secs(60))
    };
    let files = path.parent().and_then(|folder| fs::read_dir(folder).ok());
    for file in files.into_iter().flatten().flatten() {
        let name = file.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(&start) && name.ends_with(".tmp") && old(&file) {
            let _ = fs::remove_file(file.path());
        }
    }
}

/// Replace the text of a file with what `change` makes of it. A missing file
/// starts with `first`. If `change` fails, nothing is written.
pub fn update<T>(
    path: &Path,
    first: &str,
    change: impl FnOnce(&str) -> io::Result<(String, T)>,
) -> io::Result<T> {
    let held = lock(path, first)?;
    let old = contents(path, held.as_file())?;
    let (new, answer) = change(&old)?;
    if new == old {
        return Ok(answer);
    }
    if new.len() as u64 > MAX {
        return Err(problem(path, "would be larger than 32 MiB"));
    }
    let rights = regular(path)?.permissions();
    if rights.readonly() {
        return Err(problem(path, "write-protected"));
    }
    tidy(path);
    let spare = spare(path);
    let swapped = File::create_new(&spare)
        .and_then(|mut file| {
            file.write_all(new.as_bytes())?;
            file.set_permissions(rights)?;
            file.sync_all()
        })
        .and_then(|()| patient(|| fs::rename(&spare, path)));
    if swapped.is_err() {
        let _ = fs::remove_file(&spare);
    }
    drop(held);
    swapped.map(|()| answer)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A folder of its own for each test, removed at the end.
    pub struct Folder(pub PathBuf);

    impl Folder {
        pub fn new() -> Self {
            let path = spare(&std::env::temp_dir().join("found-issues-test"));
            fs::create_dir(&path).unwrap();
            Self(path.canonicalize().unwrap())
        }

        fn names(&self) -> Vec<String> {
            let entries = fs::read_dir(&self.0).unwrap();
            entries
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn many_writers_lose_nothing() {
        let folder = Folder::new();
        let path = folder.0.join("docs/list.md");
        std::thread::scope(|all| {
            for writer in 0..8 {
                let path = &path;
                all.spawn(move || {
                    for n in 0..25 {
                        update(path, "# Head\n", |old| {
                            Ok((format!("{old}{writer}-{n}\n"), ()))
                        })
                        .unwrap();
                    }
                });
            }
        });
        let text = read(&path).unwrap();
        let mut lines: Vec<_> = text.lines().collect();
        assert_eq!(lines.remove(0), "# Head");
        lines.sort_unstable();
        lines.dedup();
        assert_eq!(lines.len(), 200);
        assert_eq!(fs::read_dir(folder.0.join("docs")).unwrap().count(), 1);
    }

    #[test]
    fn a_failed_change_leaves_everything_as_it_was() {
        let folder = Folder::new();
        let path = folder.0.join("list.md");
        fs::write(&path, "old\r\nno newline").unwrap();
        let failed: io::Result<()> = update(&path, "", |_| Err(io::Error::other("no")));
        assert_eq!(failed.unwrap_err().to_string(), "no");
        assert_eq!(read(&path).unwrap(), "old\r\nno newline");
        assert_eq!(folder.names(), ["list.md"]);
    }

    #[test]
    fn missing_is_empty_and_other_text_is_refused() {
        let folder = Folder::new();
        assert_eq!(read(&folder.0.join("none")).unwrap(), "");
        assert!(read(&folder.0).is_err());
        let path = folder.0.join("list.md");
        fs::write(&path, b"caf\xe9").unwrap();
        assert!(read(&path).unwrap_err().to_string().contains("UTF-8"));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_refused_and_rights_stay() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let folder = Folder::new();
        let (target, link) = (folder.0.join("target"), folder.0.join("link"));
        fs::write(&target, "private").unwrap();
        symlink(&target, &link).unwrap();
        assert!(read(&link).is_err());
        assert!(update(&link, "", |_| Ok(("x".into(), ()))).is_err());
        assert_eq!(fs::read_to_string(&target).unwrap(), "private");

        fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).unwrap();
        update(&target, "", |_| Ok(("new".into(), ()))).unwrap();
        let mode = target.metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o640);

        fs::set_permissions(&target, fs::Permissions::from_mode(0o440)).unwrap();
        assert!(update(&target, "", |_| Ok(("x".into(), ()))).is_err());
        assert_eq!(fs::read_to_string(&target).unwrap(), "new");
    }

    #[cfg(unix)]
    #[test]
    fn a_new_file_is_never_written_through_a_link() {
        let folder = Folder::new();
        let (path, other) = (folder.0.join("list.md"), folder.0.join("other"));
        fs::write(&other, "private").unwrap();
        for n in 0..500 {
            let name = format!(".list.md.{}-{n}.tmp", std::process::id());
            std::os::unix::fs::symlink(&other, folder.0.join(name)).unwrap();
        }
        drop(lock(&path, "first").unwrap());
        assert_eq!(fs::read_to_string(&other).unwrap(), "private");
        assert_eq!(fs::read_to_string(&path).unwrap(), "first");
        assert_eq!(folder.names().len(), 502);
    }
}
