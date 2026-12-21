//! Local 3.x duplicate guards. Never run an older CLI, probe a PID,
//! print item contents, follow a recorded path or contact GitHub.
use super::{origin, unknown};
use crate::{project, storage};
use std::collections::HashSet;
use std::env;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Default)]
pub struct Jobs {
    queued: usize,
    running: usize,
    prs: usize,
    worktrees: usize,
    files: HashSet<String>,
    ignore_case: bool,
    sweep: bool,
}

fn state() -> io::Result<PathBuf> {
    env::var_os("FOUND_ISSUES_STATE_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".claude/found-issues")))
        .filter(|p| p.is_absolute())
        .ok_or_else(unknown)
}

pub(super) fn paused() -> io::Result<bool> {
    if matches!(
        env::var("FOUND_ISSUES_AUTOFIX").as_deref(),
        Ok("off" | "0" | "false" | "no")
    ) {
        return Ok(true);
    }
    state()?.join("autofix/disabled").try_exists()
}

// Match the expanded origin first and fall back to the stored one, like
// lib/repo-id.sh. Ignore userinfo and keep it out of every diagnostic.
pub(super) fn slug((configured, actual): &(String, String)) -> io::Result<Option<&str>> {
    let url = if actual.contains("github.com") {
        actual
    } else {
        configured
    };
    let Some((prefix, tail)) = url.split_once("github.com") else {
        return Ok(None);
    };
    let user = match prefix.split_once("://") {
        Some(("http" | "https" | "ssh" | "git", value)) => value,
        Some(_) => return Err(unknown()),
        None => prefix,
    };
    if !user.is_empty() && (!user.ends_with('@') || user.contains('/')) {
        return Err(unknown());
    }
    let raw = tail
        .strip_prefix(['/', ':'])
        .ok_or_else(unknown)?
        .trim_end_matches('/');
    let name = raw.strip_suffix(".git").unwrap_or(raw);
    let (owner, repo) = name.split_once('/').ok_or_else(unknown)?;
    for part in [owner, repo] {
        if matches!(part, "" | "." | "..")
            || !part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return Err(unknown());
        }
    }
    Ok(Some(name))
}

// Claims and crash recovery move records in both directions. Compare the
// directory identities and timestamps across the entire scan, including
// absent folders. Recheck before each verification step in review::select.
type Stamp = (u64, u64, i64, i64, i64, i64);
fn stamp(path: &Path) -> io::Result<Option<Stamp>> {
    match path.symlink_metadata() {
        Ok(m) if m.is_dir() => Ok(Some((
            m.dev(),
            m.ino(),
            m.ctime(),
            m.ctime_nsec(),
            m.mtime(),
            m.mtime_nsec(),
        ))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        _ => Err(unknown()),
    }
}

fn field<'a>(text: &'a str, key: &str) -> io::Result<&'a str> {
    let mut matches = text.lines().filter_map(|line| line.strip_prefix(key));
    let value = matches.next().unwrap_or("");
    if matches.next().is_some() {
        return Err(unknown());
    }
    Ok(value)
}

impl Jobs {
    pub fn inspect(root: &Path) -> io::Result<Self> {
        let mut jobs = Self::default();
        let base = state()?;
        let parent = base.join("autofix");
        if stamp(&base)?.is_none() || stamp(&parent)?.is_none() {
            return Ok(jobs);
        }
        let Some(urls) = origin(root)? else {
            return Ok(jobs);
        };
        let Some(name) = slug(&urls)? else {
            return Ok(jobs);
        };
        let bucket = parent.join(name.replace('/', "__"));
        if stamp(&bucket)?.is_none() {
            return Ok(jobs);
        }
        jobs.ignore_case = project::flag(root, "core.ignorecase")?;
        let folders = ["queue", "running", "inflight"];
        let snapshot = || {
            folders
                .iter()
                .map(|f| stamp(&bucket.join(f)))
                .collect::<io::Result<Vec<_>>>()
        };
        let before = snapshot()?;
        let mut ids = HashSet::new();
        for (folder, exists) in folders.into_iter().zip(&before) {
            if exists.is_none() {
                continue;
            }
            for item in fs::read_dir(bucket.join(folder))? {
                let item = item?;
                let id = item.file_name().into_string().map_err(|_| unknown())?;
                if id.starts_with('.') {
                    continue;
                }
                if ids.len() >= 256 || !ids.insert(id.clone()) {
                    return Err(unknown());
                }
                let file = storage::open(&base, &item.path(), storage::Access::Read)?;
                let text = storage::contents(&file, 65536)?;
                if folder == "inflight" {
                    jobs.inflight(&text)?;
                } else {
                    jobs.record(name, &id, &text)?;
                    jobs.queued += usize::from(folder == "queue");
                    jobs.running += usize::from(folder == "running");
                }
            }
        }
        if before != snapshot()? {
            return Err(unknown());
        }
        Ok(jobs)
    }

    // lib/canonicalize.sh accepts ./, backslashes and the old checkout's
    // absolute prefix. Compare lexical names only, never open these paths.
    fn remember(&mut self, path: &str, root: Option<&str>) -> io::Result<()> {
        let raw = path.trim().replace('\\', "/");
        let mut path = raw.as_str();
        while let Some(rest) = path.strip_prefix("./") {
            path = rest;
        }
        if let Some(root) = root {
            if let Some(relative) = path.strip_prefix(root).and_then(|p| p.strip_prefix('/')) {
                path = relative;
            }
        }
        if !project::relative(path) {
            return Err(unknown());
        }
        self.files.insert(if self.ignore_case {
            path.to_lowercase()
        } else {
            path.to_owned()
        });
        Ok(())
    }

    fn key(&mut self, key: &str) -> io::Result<()> {
        let (path, rest) = key.split_once(':').ok_or_else(unknown)?;
        let (line, _) = rest.split_once(':').ok_or_else(unknown)?;
        if !line.bytes().all(|b| b.is_ascii_digit()) {
            return Err(unknown());
        }
        self.remember(path, None)
    }

    fn record(&mut self, slug: &str, id: &str, text: &str) -> io::Result<()> {
        let root = field(text, "root=")?;
        if field(text, "slug=")? != slug
            || field(text, "id=")? != id
            || !Path::new(root).is_absolute()
        {
            return Err(unknown());
        }
        match field(text, "kind=")? {
            "sweep" => self.sweep = true,
            "spot" => {
                let loc = field(text, "loc=")?;
                let path = loc.rsplit_once(':').map_or(loc, |(p, _)| p);
                self.remember(path, Some(root))?;
                let key = field(text, "key=")?;
                if !key.is_empty() {
                    self.key(key)?;
                }
            }
            _ => return Err(unknown()),
        }
        self.prs += usize::from(!field(text, "pr=")?.is_empty());
        self.worktrees += usize::from(!field(text, "wt=")?.is_empty());
        Ok(())
    }

    // 3.x deliberately omits the ledger annotation when the PR will land
    // on the checkout's branch. Its separate guard lives for 14 days.
    fn inflight(&mut self, text: &str) -> io::Result<()> {
        let timestamp = field(text, "ts=")?.parse::<u64>().map_err(|_| unknown())?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| unknown())?
            .as_secs();
        if timestamp == 0 || field(text, "pr=")?.is_empty() {
            return Err(unknown());
        }
        if now.saturating_sub(timestamp) < 14 * 86400 {
            self.key(field(text, "key=")?)?;
            self.prs += 1;
        }
        Ok(())
    }

    pub fn covers(&self, base: &Path, path: &str) -> bool {
        if self.sweep || self.files.is_empty() {
            return self.sweep;
        }
        let matches = |name: &str| {
            if self.ignore_case {
                self.files.contains(&name.to_lowercase())
            } else {
                self.files.contains(name)
            }
        };
        if base.as_os_str().is_empty() {
            matches(path)
        } else {
            base.join(path).to_str().is_none_or(matches)
        }
    }

    pub fn describe(&self, out: &mut impl Write) -> io::Result<()> {
        writeln!(out, "Local 3.x records for the current origin: {} queued, {} running, {} PR references, {} worktree references.",
                 self.queued, self.running, self.prs, self.worktrees)
    }
}
