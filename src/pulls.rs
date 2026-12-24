//! What became of the pull requests that the list knows. Asking GitHub takes a
//! second, and a status line is drawn all the time. So a process of its own asks
//! now and then, and everybody else reads what it wrote down.
use crate::git::git;
use crate::kept::Branches;
use crate::list::{List, Row};
use crate::project::Project;
use crate::work::{self, now, Work};
use crate::{settings, ship, store, turn};
use reader::parse::Status;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::io;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const FORGOTTEN: u64 = 30 * 24 * HOUR;
/// GitHub answers one question after the other, and the rest can wait.
pub const AT_ONCE: usize = 20;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Now {
    Ready,
    Failing,
    Conflict,
    /// Open, and nobody knows more.
    Open,
    Draft,
    Running,
    /// A review is missing, or another rule of the project.
    Blocked,
    /// It merges by itself as soon as it can.
    Alone,
    /// Arrived in the default branch.
    Merged,
    Closed,
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct Pull {
    now: Now,
    asked: u64,
    #[serde(default)]
    commit: Option<String>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Pulls {
    /// When somebody last asked. A minute later the next one may.
    tried: u64,
    known: BTreeMap<String, Pull>,
}

/// The address of a pull request, and whether we made it.
type Wanted = BTreeMap<String, bool>;

/// What version 3 wrote down, for an entry that is not closed. A project can
/// come from anybody, so nothing but GitHub itself is asked about it.
pub fn old(row: &Row) -> Option<String> {
    let url = ship::link(row.tag("PR")?)?;
    let (repo, number) = url
        .strip_prefix("https://github.com/")?
        .split_once("/pull/")?;
    let same = ship::link(&format!("{repo}#{number}"))? == url;
    (same && row.entry.status != Status::Fixed).then_some(url)
}

fn wanted(list: &List, all: &[Work]) -> Wanted {
    let mut wanted: Wanted = list
        .rows
        .iter()
        .filter_map(|row| Some((old(row)?, false)))
        .collect();
    let ours = all.iter().filter(|work| work.waits_for_merge());
    wanted.extend(ours.filter_map(|work| Some((work.url.clone()?, true))));
    wanted
}

impl Pulls {
    /// A folder without Git has no place of its own for this.
    fn file(project: &Project) -> io::Result<PathBuf> {
        Ok(match &project.shared {
            Some(shared) => shared.join("found-issues/pulls.json"),
            None => settings::everywhere()?.with_file_name("pulls.json"),
        })
    }

    pub fn load(project: &Project) -> Self {
        let text = Self::file(project).and_then(|path| store::read(&path));
        serde_json::from_str(&text.unwrap_or_default()).unwrap_or_default()
    }

    fn change<T>(
        project: &Project,
        edit: impl FnOnce(&mut Self) -> io::Result<T>,
    ) -> io::Result<T> {
        store::update(&Self::file(project)?, "", |text| {
            let mut pulls: Self = serde_json::from_str(text).unwrap_or_default();
            let done = edit(&mut pulls)?;
            let recent = |pull: &Pull| now().saturating_sub(pull.asked) < FORGOTTEN;
            pulls.known.retain(|_, pull| recent(pull));
            Ok((serde_json::to_string(&pulls)? + "\n", done))
        })
    }

    pub fn now(&self, url: &str) -> Now {
        self.known.get(url).map_or(Now::Unknown, |pull| pull.now)
    }

    /// The commit that it became.
    pub fn commit(&self, url: &str) -> Option<&str> {
        self.known.get(url)?.commit.as_deref()
    }

    /// Whether the pull request that version 3 noted has arrived, and as what.
    pub fn arrived(&self, row: &Row) -> Option<&str> {
        let pull = self.known.get(&old(row)?)?;
        pull.commit.as_deref().filter(|_| pull.now == Now::Merged)
    }

    fn due(&self, url: &str, ours: bool) -> bool {
        let Some(pull) = self.known.get(url) else {
            return true;
        };
        let wait = match (pull.now, ours) {
            (Now::Merged, _) => return false,
            (Now::Unknown, true) => 10 * MINUTE,
            // Somebody can open it again.
            (Now::Closed, true) => HOUR,
            (_, true) => 2 * MINUTE,
            (_, false) => HOUR,
        };
        now().saturating_sub(pull.asked) >= wait
    }

    fn any_due(&self, wanted: &Wanted) -> bool {
        wanted.iter().any(|(url, ours)| self.due(url, *ours))
    }
}

/// Ask in the background if it is time. Whoever draws a line doesn't wait.
pub fn ask_soon(project: &Project, list: &List, all: &[Work]) {
    let wanted = wanted(list, all);
    let early = |pulls: &Pulls| now().saturating_sub(pulls.tried) < MINUTE;
    let pulls = Pulls::load(project);
    if early(&pulls) || !pulls.any_due(&wanted) {
        return;
    }
    // Many sessions can draw their line at once.
    let first = Pulls::change(project, |pulls| {
        let first = !early(pulls);
        pulls.tried = now();
        Ok(first)
    });
    if first.is_ok_and(|first| first) {
        let _ = start(project);
    }
}

fn start(project: &Project) -> io::Result<()> {
    let mut command = Command::new(env::current_exe()?);
    command
        .args(["status", "--ask", "--cwd"])
        .arg(&project.base)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    windows::alone(&mut command);
    command.spawn().map(drop)
}

#[cfg(windows)]
mod windows {
    use std::ffi::c_void;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const NO_WINDOW: u32 = 0x0800_0000;
    const INHERIT: u32 = 1;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetStdHandle(which: u32) -> *mut c_void;
        fn SetHandleInformation(handle: *mut c_void, mask: u32, flags: u32) -> i32;
    }

    /// Without a window, and without our output: whoever reads that would wait
    /// until the new process has ended as well.
    pub fn alone(command: &mut Command) {
        command.creation_flags(NO_WINDOW);
        for which in [-10_i32, -11, -12] {
            // Both only look at a number that the system gave us.
            unsafe { SetHandleInformation(GetStdHandle(which as u32), INHERIT, 0) };
        }
    }
}

/// Ask about those that are due, and write it down.
pub fn ask(project: &Project, limit: usize) -> io::Result<()> {
    let data = store::read(&project.list)?;
    let list = List::read(&data);
    let wanted = wanted(&list, &work::all(project));
    let pulls = Pulls::load(project);
    let due = wanted.iter().filter(|(url, ours)| pulls.due(url, **ours));
    // Ours first. The others are old.
    let mut due: Vec<_> = due.collect();
    due.sort_by_key(|(_, ours)| !**ours);
    for (url, ours) in due.into_iter().take(limit) {
        let (now, commit) = question(project, url, *ours);
        let pull = Pull {
            now,
            asked: work::now(),
            commit,
        };
        Pulls::change(project, |pulls| {
            pulls.known.insert(url.clone(), pull);
            // The next question can take two minutes, and nobody else asks then.
            pulls.tried = work::now() + MINUTE;
            Ok(())
        })?;
    }
    turn::known(project, &Pulls::load(project));
    Ok(())
}

const FIELDS: &str =
    "state,mergeCommit,baseRefName,isDraft,mergeStateStatus,autoMergeRequest,statusCheckRollup";

fn question(project: &Project, url: &str, ours: bool) -> (Now, Option<String>) {
    let Some(about) = ship::about(project, url, FIELDS) else {
        return (Now::Unknown, None);
    };
    match about["state"].as_str() {
        Some("MERGED") => {
            let commit = about["mergeCommit"]["oid"].as_str().map(str::to_owned);
            // Ours went where the fix began. An old one can sit in some branch,
            // or in another project whose changes are not here yet.
            let main = || ship::default_branch(project, url);
            let there = ours
                || commit.as_ref().is_some_and(|it| in_default(project, it))
                || belongs(project, url)
                    && main().is_some_and(|name| about["baseRefName"] == *name);
            match there && commit.is_some() {
                true => (Now::Merged, commit),
                false => (Now::Unknown, None),
            }
        }
        Some("CLOSED") => (Now::Closed, None),
        Some("OPEN") => (open(&about), None),
        _ => (Now::Unknown, None),
    }
}

/// A folder without Git can note the pull requests of any project.
fn belongs(project: &Project, url: &str) -> bool {
    let args = ["config", "--get-regexp", r"^remote\..*\.url$"];
    let remotes = || git(&project.root, &args).unwrap_or_default();
    project.shared.is_none() || remotes().lines().any(|remote| leads_to(remote, url))
}

fn leads_to(remote: &str, url: &str) -> bool {
    let repo = url.strip_prefix("https://github.com/");
    let Some((repo, _)) = repo.and_then(|rest| rest.split_once("/pull/")) else {
        return false;
    };
    let remote = remote.trim_end().trim_end_matches('/').to_lowercase();
    let remote = remote.strip_suffix(".git").unwrap_or(&remote);
    let before = remote.strip_suffix(&repo.to_lowercase());
    before.is_some_and(|before| before.ends_with(['/', ':']))
}

/// The branch it was merged into can have arrived later.
fn in_default(project: &Project, commit: &str) -> bool {
    let all = Branches::read(project).map(|branches| branches.default);
    all.unwrap_or_default().iter().any(|branch| {
        let args = ["merge-base", "--is-ancestor", commit, branch];
        git(&project.root, &args).is_ok()
    })
}

/// What an open pull request waits for.
fn open(about: &Value) -> Now {
    let checks = about["statusCheckRollup"].as_array();
    let checks = checks.into_iter().flatten();
    // Stopped, because a newer run of the same check took its place.
    let stopped = |check: &Value| check["conclusion"] == "CANCELLED";
    let again = |check: &Value| {
        let mut others = checks.clone();
        let same = |other: &Value| {
            ["name", "workflowName"]
                .iter()
                .all(|it| other[it] == check[it])
        };
        others.any(|other| same(other) && !stopped(other))
    };
    let valid = checks.clone().filter(|it| !(stopped(it) && again(it)));
    let checks: BTreeSet<_> = valid.map(result).collect();
    let state = about["mergeStateStatus"].as_str();
    // Then GitHub itself doesn't mind an older failure any more.
    let fine = matches!(state, Some("CLEAN" | "HAS_HOOKS"));
    match state {
        Some("DIRTY") => Now::Conflict,
        _ if checks.contains("failed") && !fine => Now::Failing,
        _ if about["isDraft"] == true => Now::Draft,
        _ if !about["autoMergeRequest"].is_null() => Now::Alone,
        _ if checks.contains("running") => Now::Running,
        Some("BLOCKED" | "BEHIND") => Now::Blocked,
        Some("CLEAN" | "HAS_HOOKS" | "UNSTABLE") => Now::Ready,
        _ => Now::Open,
    }
}

/// A check has a status and a conclusion, or only a state.
fn result(check: &Value) -> &'static str {
    let word = ["conclusion", "state", "status"]
        .into_iter()
        .filter_map(|name| check[name].as_str())
        .find(|word| !word.is_empty());
    match word.unwrap_or_default() {
        "SUCCESS" | "NEUTRAL" | "SKIPPED" => "passed",
        "FAILURE" | "ERROR" | "TIMED_OUT" | "CANCELLED" | "ACTION_REQUIRED" | "STARTUP_FAILURE" => {
            "failed"
        }
        _ => "running",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_github_is_asked_about_an_entry() {
        let url = |tag: &str| {
            let line = format!("- [open] 2026-12-01 a.py:1 — x (PR: {tag})");
            old(&Row::parse(&line).unwrap())
        };
        let page = Some("https://github.com/o/r/pull/7".to_owned());
        assert_eq!(url("o/r#7"), page);
        assert_eq!(url("https://github.com/o/r/pull/7"), page);
        for other in [
            "https://example.org/o/r/pull/7",
            "https://github.com@example.org/o/r/pull/7",
            "https://github.com/o/r/pull/7/files",
            "https://github.com/o/../r/pull/7",
            "--web",
            "7",
        ] {
            assert_eq!(url(other), None, "{other}");
        }
    }

    #[test]
    fn a_remote_leads_to_its_pull_requests() {
        let url = "https://github.com/Some/Tool/pull/7";
        for remote in [
            "remote.origin.url https://github.com/some/tool.git",
            "remote.origin.url https://github.com/Some/Tool/",
            "remote.up.url git@github.com:Some/Tool.git",
        ] {
            assert!(leads_to(remote, url), "{remote}");
        }
        for remote in [
            "remote.origin.url https://github.com/awesome/tool.git",
            "remote.origin.url https://github.com/some/tools",
            "",
        ] {
            assert!(!leads_to(remote, url), "{remote}");
        }
    }

    #[test]
    fn a_check_that_ran_again_counts_once() {
        let check = |name: &str, conclusion: &str| json!({"name": name, "conclusion": conclusion});
        let (old, new) = (check("a", "CANCELLED"), check("a", "SUCCESS"));
        let mut other = new.clone();
        other["workflowName"] = json!("another");
        for (state, checks, expected) in [
            ("BLOCKED", json!([old, new]), Now::Blocked),
            ("BLOCKED", json!([new, old]), Now::Blocked),
            ("BLOCKED", json!([old, check("a", "")]), Now::Running),
            ("UNSTABLE", json!([old, other]), Now::Failing),
            ("UNSTABLE", json!([old, old]), Now::Failing),
            ("CLEAN", json!([check("a", "FAILURE"), new]), Now::Ready),
        ] {
            let about = json!({"mergeStateStatus": state, "statusCheckRollup": checks});
            assert_eq!(open(&about), expected, "{about}");
        }
    }

    #[test]
    fn an_open_pull_request_waits_for_something() {
        let check =
            |status: &str, conclusion: &str| json!({"status": status, "conclusion": conclusion});
        let (good, bad) = (check("COMPLETED", "SUCCESS"), check("COMPLETED", "FAILURE"));
        let runs = check("IN_PROGRESS", "");
        for (state, checks, expected) in [
            ("CLEAN", json!([good, {"state": "SUCCESS"}]), Now::Ready),
            ("CLEAN", json!([]), Now::Ready),
            ("CLEAN", json!(null), Now::Ready),
            ("BLOCKED", json!([good, bad, runs]), Now::Failing),
            ("BLOCKED", json!([good, runs]), Now::Running),
            ("BLOCKED", json!([{"state": "PENDING"}]), Now::Running),
            ("BLOCKED", json!([good]), Now::Blocked),
            ("DIRTY", json!([good]), Now::Conflict),
            ("UNKNOWN", json!([good]), Now::Open),
        ] {
            let mut about = json!({"mergeStateStatus": state, "statusCheckRollup": checks});
            assert_eq!(open(&about), expected, "{about}");
            about["autoMergeRequest"] = json!({"enabledAt": "x"});
            let alone = !matches!(expected, Now::Conflict | Now::Failing);
            assert_eq!(open(&about) == Now::Alone, alone, "{about}");
        }
        let draft =
            json!({"mergeStateStatus": "BLOCKED", "isDraft": true, "autoMergeRequest": null});
        assert_eq!(open(&draft), Now::Draft);
    }
}
