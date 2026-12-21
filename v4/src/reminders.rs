//! One bounded slot per session hash. Losing a slot costs a reminder,
//! never ledger data or authorization. Store only hashes and counts.
use rustix::fs::{mkdirat, openat, Mode, OFlags};
use rustix::io::Errno;
use serde::{Deserialize, Serialize};
use std::env;
use std::fs::{self, File};
use std::io::{self, Read, Seek, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Component, Path, PathBuf};

const CAPACITY: usize = 80;
const LIMIT: u64 = 8192;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub file: u64,
    pub version: u64,
    pub pending: usize,
}

pub enum Event {
    Start,
    Touched(Vec<Change>, bool),
    Deliver,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct State {
    session: u64,
    started: bool,
    seen: Vec<Change>,
}

impl State {
    fn update(&mut self, event: Event) -> Option<usize> {
        match event {
            Event::Start if self.started => None,
            Event::Start => {
                self.started = true;
                Some(1)
            }
            Event::Deliver => {
                let count = self
                    .seen
                    .iter_mut()
                    .map(|c| std::mem::take(&mut c.pending))
                    .fold(0usize, usize::saturating_add);
                (count != 0).then_some(count)
            }
            Event::Touched(changes, delay) => {
                let mut count = 0;
                for mut change in changes {
                    if let Some(index) = self.seen.iter().position(|e| e.file == change.file) {
                        if self.seen[index].version == change.version {
                            continue;
                        }
                        self.seen.remove(index);
                    }
                    if self.seen.len() == CAPACITY {
                        self.seen.remove(0);
                    }
                    count += change.pending;
                    if !delay {
                        change.pending = 0;
                    }
                    self.seen.push(change);
                }
                (count > 0).then_some(if delay { 0 } else { count })
            }
        }
    }
}

fn invalid() -> io::Error {
    io::Error::other("unusable reminder cache")
}

fn directory(cwd: &Path, create: bool) -> io::Result<File> {
    let base = env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .filter(|p| p.is_absolute() && !p.components().any(|c| c == Component::ParentDir))
        .ok_or_else(invalid)?;
    // A checkout may itself be named found-issues under the cache base.
    let destination = base.join("found-issues/v4");
    let ancestor = destination
        .ancestors()
        .find(|dir| dir.exists())
        .ok_or_else(invalid)?;
    let root = crate::storage::boundary(cwd)?.unwrap_or(cwd);
    if ancestor.canonicalize()?.starts_with(root) {
        return Err(invalid());
    }
    if create {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&base)?;
    }
    let flags = OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::DIRECTORY | OFlags::RDONLY;
    let mut folder: File = rustix::fs::open(base, flags, Mode::empty())?.into();
    for name in ["found-issues", "v4"] {
        if create {
            if let Err(e) = mkdirat(&folder, name, Mode::from_raw_mode(0o700)) {
                if e != Errno::EXIST {
                    return Err(e.into());
                }
            }
        }
        folder = openat(&folder, name, flags, Mode::empty())?.into();
    }
    Ok(folder)
}

fn slot(cwd: &Path, session: u64, create: bool) -> io::Result<File> {
    let folder = directory(cwd, create)?;
    let mut flags = OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::RDWR;
    if create {
        flags |= OFlags::CREATE;
    }
    let file: File = openat(
        folder,
        format!("{:02x}.seen", session % 256),
        flags,
        Mode::from_raw_mode(0o600),
    )?
    .into();
    file.try_lock()?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.nlink() != 1 || meta.len() > LIMIT || meta.mode() & 0o077 != 0 {
        return Err(invalid());
    }
    Ok(file)
}

pub fn remember(cwd: &Path, session: u64, event: Event) -> io::Result<usize> {
    let mut f = slot(cwd, session, !matches!(event, Event::Deliver))?;
    let mut bytes = Vec::new();
    (&f).take(LIMIT + 1).read_to_end(&mut bytes)?;
    let mut state = State {
        session,
        started: false,
        seen: Vec::new(),
    };
    if !bytes.is_empty() {
        let previous: State = serde_json::from_slice(&bytes)?;
        if previous.seen.len() > CAPACITY || bytes.len() as u64 > LIMIT {
            return Err(invalid());
        }
        if previous.session == session {
            state = previous;
        }
    }
    let Some(count) = state.update(event) else {
        return Ok(0);
    };
    let data = serde_json::to_vec(&state)?;
    if data.len() as u64 > LIMIT {
        return Err(invalid());
    }
    f.rewind()?;
    f.write_all(&data)?;
    f.set_len(data.len() as u64)?;
    Ok(count)
}
