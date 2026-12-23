//! A private record of every run, so that a cap and an earlier result survive the session.
use crate::project;
use serde_json::{json, Value};
use std::env;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

pub struct Receipts {
    dir: PathBuf,
    /// Names the files of this run.
    run: String,
}

fn state() -> io::Result<PathBuf> {
    env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .filter(|p| p.is_absolute())
        .map(|p| p.join("found-issues/autofix"))
        .ok_or_else(|| io::Error::other("HOME is not set"))
}

fn now() -> time::OffsetDateTime {
    time::OffsetDateTime::now_utc()
}

pub fn today() -> String {
    now().date().to_string()
}

impl Receipts {
    /// All linked worktrees of a clone share one folder.
    pub fn open(root: &Path) -> io::Result<Self> {
        let common = crate::upgrade::one(root, &["rev-parse", "--git-common-dir"], false)?
            .ok_or_else(|| io::Error::other("cannot identify this clone"))?;
        let clone = root.join(common).canonicalize()?;
        let id = project::fingerprint(root, |input| {
            input.write_all(clone.as_os_str().as_encoded_bytes())
        })?;
        let dir = state()?.join(&id[..16]);
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)?;
        let t = now();
        let clock = format!("{:02}{:02}{:02}", t.hour(), t.minute(), t.second());
        let run = format!("{}T{clock}-{}", t.date(), std::process::id());
        Ok(Self { dir, run })
    }

    fn all(&self) -> io::Result<Vec<(String, Value)>> {
        let mut out = Vec::new();
        for entry in fs::read_dir(&self.dir)? {
            let path = entry?.path();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if !name.ends_with(".json") {
                continue;
            }
            let data = serde_json::from_slice(&fs::read(&path)?);
            out.push((name.into_owned(), data.unwrap_or_default()));
        }
        Ok(out)
    }

    /// Runs of today that reached a model. An unreadable record counts too.
    pub fn spent_today(&self) -> io::Result<usize> {
        let today = today();
        let ours =
            |(name, data): &(String, Value)| name.starts_with(&today) && data["requests"] != 0;
        Ok(self.all()?.iter().filter(|r| ours(r)).count())
    }

    /// The pull request of an earlier run for the same report.
    pub fn earlier(&self, issue: &str) -> io::Result<Option<String>> {
        Ok(self
            .all()?
            .into_iter()
            .filter(|(_, data)| data["issue_id"] == issue)
            .find_map(|(_, data)| data["pull_request"].as_str().map(str::to_owned)))
    }

    /// Replace the record in one step, so that a crash leaves the old one or the new one.
    fn write(&self, end: &str, data: &[u8]) -> io::Result<PathBuf> {
        let part = self.dir.join(format!("{}.part", self.run));
        let path = self.dir.join(format!("{}.{end}", self.run));
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&part)?;
        file.write_all(data)?;
        file.sync_all()?;
        fs::rename(&part, &path)?;
        Ok(path)
    }

    /// Count a run before its first request. If it is killed, this record stays.
    pub fn begin(&self, issue: &Value) -> io::Result<()> {
        let record = json!({"status":"unfinished", "issue":issue});
        self.write("json", format!("{record:#}\n").as_bytes())
            .map(drop)
    }

    /// Save the result and, if there is one, its patch. Returns the patch file.
    pub fn save(&self, result: &Value, patch: Option<&str>) -> io::Result<Option<PathBuf>> {
        self.write("json", format!("{result:#}\n").as_bytes())?;
        patch.map(|p| self.write("patch", p.as_bytes())).transpose()
    }
}
