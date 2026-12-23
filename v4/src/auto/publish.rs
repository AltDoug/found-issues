//! Commit on top of the default branch, push a new branch and open a pull request.
//! The checkout, its index and its branches stay as they are.
use super::host::program;
use crate::{project, review};
use reader::parse::{Entry, Status};
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

pub struct Base {
    pub branch: String,
    pub revision: String,
}

fn text(out: Output, failed: &str) -> Result<String, String> {
    if !out.status.success() {
        // Git and GitHub errors can carry a URL with a sign-in. Only show the last line.
        let why = String::from_utf8_lossy(&out.stderr);
        let why = why
            .lines()
            .rfind(|s| !s.trim().is_empty() && !s.contains("://"));
        return Err(format!("{failed} {}", why.unwrap_or_default())
            .trim()
            .to_owned());
    }
    String::from_utf8(out.stdout)
        .map(|s| s.trim_end().to_owned())
        .map_err(|_| failed.to_owned())
}

fn git(root: &Path, args: &[&str], failed: &str) -> Result<String, String> {
    let out = project::command(root, args).output();
    text(out.map_err(|_| failed.to_owned())?, failed)
}

impl Base {
    /// The remote's own default branch. A trial run uses what was fetched last.
    pub fn find(root: &Path, trial: bool) -> Result<Self, String> {
        let failed = "Cannot find the default branch of origin.";
        let branch = if trial {
            let name = git(root, &["symbolic-ref", "refs/remotes/origin/HEAD"], failed)?;
            name.strip_prefix("refs/remotes/origin/")
                .ok_or(failed)?
                .to_owned()
        } else {
            let list = git(root, &["ls-remote", "--symref", "origin", "HEAD"], failed)?;
            let line = list
                .lines()
                .find_map(|s| s.strip_prefix("ref: refs/heads/"));
            let name = line.and_then(|s| s.split('\t').next()).ok_or(failed)?;
            let source = format!("+refs/heads/{name}:refs/remotes/origin/{name}");
            git(
                root,
                &["fetch", "--quiet", "--no-tags", "origin", &source],
                "Cannot fetch origin.",
            )?;
            name.to_owned()
        };
        let revision = git(
            root,
            &[
                "rev-parse",
                "--verify",
                &format!("refs/remotes/origin/{branch}^{{commit}}"),
            ],
            failed,
        )?;
        Ok(Self { branch, revision })
    }

    pub fn object(&self, root: &Path, path: &str) -> Result<String, String> {
        let name = format!("{}:{path}", self.revision);
        git(
            root,
            &["rev-parse", "--verify", &name],
            "The file is not on the default branch.",
        )
    }

    pub fn read(&self, root: &Path, path: &str) -> Option<String> {
        let name = format!("{}:{path}", self.revision);
        let out = project::command(root, &["cat-file", "blob", &name])
            .output()
            .ok()?;
        String::from_utf8(out.stdout)
            .ok()
            .filter(|_| out.status.success())
    }
}

/// Finished reports of the issue list move here, next to it.
pub const ARCHIVE: &str = "found-issues-archive.md";

/// Why the default branch does not want this fix any more. A checkout can be behind.
/// Both sides give their issue list and its archive.
pub fn settled(
    theirs: &[String],
    ours: &[String],
    path: &str,
    symptom: &str,
) -> Option<&'static str> {
    let same = |row: &Entry| row.summary_path == Some(path) && row.symptom == Some(symptom);
    let fixes = |texts: &[String]| {
        let mut n = 0;
        for text in texts {
            reader::ledger::visit(text, None, |row| {
                n += usize::from(same(&row) && row.status == Status::Fixed);
            });
        }
        n
    };
    let (mut ready, mut why) = (false, None);
    for text in theirs {
        reader::ledger::visit(text, None, |row| {
            if same(&row) && row.status != Status::Fixed {
                match review::reason(&row) {
                    None => ready = true,
                    found => why = why.or(found),
                }
            }
        });
    }
    // The same report can come back. Only a fix that we do not know of yet counts.
    let new = fixes(theirs) > fixes(ours);
    let why = why.or(new.then_some("This issue is no longer open."));
    why.filter(|_| !ready)
}

/// Close the report in the same commit, so that both reach the default branch together.
pub fn closed(ledger: &str, entry: &str, today: &str) -> Option<String> {
    let mut found = ledger
        .split_inclusive('\n')
        .filter(|s| s.trim_end_matches(['\r', '\n']) == entry);
    let line = found.next()?;
    if found.next().is_some() {
        return None;
    }
    let rest = entry.strip_prefix("- [open]")?;
    let new = format!("- [fixed]{rest} (verified: ai) (fixed: {today})");
    let start = line.as_ptr() as usize - ledger.as_ptr() as usize;
    let end = start + entry.len();
    Some(format!("{}{new}{}", &ledger[..start], &ledger[end..]))
}

pub fn commit(
    root: &Path,
    private: &Path,
    base: &Base,
    files: &[(String, &str)],
    message: &str,
) -> Result<String, String> {
    let failed = "Could not create the commit.";
    let index = private.join("index");
    let run = |args: &[&str], input: Option<&str>| {
        let mut cmd = project::command(root, args);
        cmd.env("GIT_INDEX_FILE", &index)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|_| failed.to_owned())?;
        let mut stdin = child.stdin.take().expect("piped");
        let sent = stdin.write_all(input.unwrap_or_default().as_bytes());
        drop(stdin);
        let out = child.wait_with_output().map_err(|_| failed.to_owned())?;
        sent.map_err(|_| failed.to_owned())?;
        text(out, failed)
    };
    run(&["read-tree", &base.revision], None)?;
    for (path, content) in files {
        let entry = run(&["ls-tree", &base.revision, "--", path], None)?;
        let mode = entry
            .split(' ')
            .next()
            .filter(|m| m.starts_with("100"))
            .ok_or(failed)?;
        let object = run(
            &["hash-object", "-w", "--no-filters", "--stdin"],
            Some(content),
        )?;
        run(
            &[
                "update-index",
                "--cacheinfo",
                &format!("{mode},{object},{path}"),
            ],
            None,
        )?;
    }
    let tree = run(&["write-tree"], None)?;
    let commit = run(&["commit-tree", &tree, "-p", &base.revision], Some(message));
    let _ = fs::remove_file(&index);
    commit
}

/// Only create the branch. An existing one is somebody's work.
pub fn push(root: &Path, commit: &str, branch: &str) -> Result<(), String> {
    let lease = format!("--force-with-lease=refs/heads/{branch}:");
    let target = format!("{commit}:refs/heads/{branch}");
    git(
        root,
        &[
            "push",
            "--quiet",
            "--no-follow-tags",
            "--recurse-submodules=no",
            &lease,
            "origin",
            &target,
        ],
        "Could not push the branch.",
    )
    .map(drop)
}

pub fn branch_exists(root: &Path, branch: &str) -> Result<bool, String> {
    let name = format!("refs/heads/{branch}");
    let list = git(
        root,
        &["ls-remote", "origin", &name],
        "Cannot read the branches of origin.",
    )?;
    Ok(!list.is_empty())
}

pub struct GitHub(Command);

impl GitHub {
    pub fn signed_in(root: &Path) -> Result<Self, String> {
        let failed = "Install the GitHub CLI and sign in with `gh auth login`.";
        let program = program("gh", root).ok_or(failed)?;
        let mut check = Command::new(&program);
        check.args(["auth", "status", "--hostname", "github.com"]);
        let done = check.stdin(Stdio::null()).output();
        if !done.is_ok_and(|out| out.status.success()) {
            return Err(failed.into());
        }
        let mut cmd = Command::new(program);
        cmd.current_dir(root)
            .env("GH_PROMPT_DISABLED", "1")
            .stdin(Stdio::null());
        Ok(Self(cmd))
    }

    pub fn open(
        mut self,
        slug: &str,
        base: &str,
        branch: &str,
        title: &str,
        body: &Path,
    ) -> Result<String, String> {
        let failed = "The branch is pushed, but the pull request could not be opened.";
        // Name the host, so that GH_HOST cannot point somewhere else.
        let repo = format!("github.com/{slug}");
        self.0.args([
            "pr", "create", "--repo", &repo, "--base", base, "--head", branch, "--title", title,
        ]);
        self.0.args([OsStr::new("--body-file"), body.as_os_str()]);
        let out = text(self.0.output().map_err(|_| failed.to_owned())?, failed)?;
        let url = out.lines().rfind(|s| s.starts_with("https://"));
        url.map(str::to_owned).ok_or_else(|| failed.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::closed;

    #[test]
    fn only_the_exact_open_entry_is_closed() {
        let entry = "- [open] 2026-12-01 a.sh:3 — é drops a row (fix: small)";
        let ledger = format!("# Found issues\r\n\r\n{entry}\r\n{entry} twice\r\n");
        let done = closed(&ledger, entry, "2026-12-22").unwrap();
        let line = "- [fixed] 2026-12-01 a.sh:3 — é drops a row (fix: small) (verified: ai) (fixed: 2026-12-22)\r\n";
        assert_eq!(done, ledger.replacen(&format!("{entry}\r\n"), line, 1));
        assert!(closed(&format!("{entry}\n{entry}\n"), entry, "2026-12-22").is_none());
        assert!(closed("", entry, "2026-12-22").is_none());
        let deferred = entry.replace("open", "deferred");
        assert!(closed(&deferred, &deferred, "2026-12-22").is_none());
    }

    #[test]
    fn a_newer_state_on_the_default_branch_wins_over_an_old_checkout() {
        let open = "- [open] 2026-12-01 a.sh:3 — é drops a row";
        let old = "- [fixed] 2026-11-01 a.sh:9 — é drops a row (fixed: 2026-11-02)";
        let new = "- [fixed] 2026-12-01 a.sh:3 — é drops a row (fixed: 2026-12-22)";
        let settled = |theirs: [&str; 2], ours: [&str; 2]| {
            let (theirs, ours) = (theirs.map(str::to_owned), ours.map(str::to_owned));
            super::settled(&theirs, &ours, "a.sh", "é drops a row").is_some()
        };
        // Still open, not known there yet, or fixed once before and reported again.
        assert!(!settled([open, ""], [open, ""]));
        assert!(!settled(["", ""], [open, ""]));
        assert!(!settled(["", old], [open, old]));
        assert!(!settled([&format!("{old}\n{open}"), ""], [open, ""]));
        // Fixed since then, in the list or already in the archive, or in work.
        assert!(settled([new, ""], [open, ""]));
        assert!(settled(["", new], [open, ""]));
        assert!(settled(["", &format!("{old}\n{new}")], [open, old]));
        assert!(settled([&format!("{open} (PR: a/b#5)"), ""], [open, ""]));
    }
}
