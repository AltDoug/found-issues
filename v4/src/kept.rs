//! A copy of new entries in the clone's Git folder. It answers one question:
//! did this entry reach the default branch? The list itself always wins.
use crate::list::{List, Row};
use crate::project::{git, git_finds, Project};
use crate::store;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const LIMIT: usize = 200;
const TWO_DAYS: u64 = 2 * 24 * 60 * 60;

#[derive(Clone, Deserialize, Serialize)]
pub struct Kept {
    pub branch: String,
    pub line: String,
    /// When the branch was first missing, in seconds.
    #[serde(default)]
    gone: u64,
}

impl Kept {
    fn id(&self) -> String {
        Row::parse(&self.line).map(|row| row.id).unwrap_or_default()
    }
}

fn file(project: &Project) -> Option<PathBuf> {
    project.list_in_git()?;
    Some(project.shared.as_ref()?.join("found-issues/new.json"))
}

fn parse(text: &str) -> Vec<Kept> {
    serde_json::from_str(text).unwrap_or_default()
}

fn load(project: &Project) -> Vec<Kept> {
    let text = file(project).and_then(|path| store::read(&path).ok());
    text.map(|text| parse(&text)).unwrap_or_default()
}

// Some hosts let an agent write to the project but not to its Git folder.
// Recording must work there too, so a failure here is never reported.
fn change(project: &Project, edit: impl FnOnce(&mut Vec<Kept>)) {
    let Some(path) = file(project) else { return };
    let _ = store::update(&path, "[]", |old| {
        let mut all = parse(old);
        edit(&mut all);
        let extra = all.len().saturating_sub(LIMIT);
        all.drain(..extra);
        Ok((serde_json::to_string_pretty(&all)?, ()))
    });
}

pub fn add(project: &Project, line: &str) {
    let new = Kept {
        // Empty without a branch. It then counts as gone.
        branch: project.branch().unwrap_or_default(),
        line: line.to_owned(),
        gone: 0,
    };
    change(project, |all| {
        all.retain(|kept| kept.id() != new.id());
        all.push(new);
    });
}

pub fn forget(project: &Project, id: &str) {
    change(project, |all| all.retain(|kept| kept.id() != id));
}

pub fn find(project: &Project, id: &str) -> Vec<Kept> {
    let mut all = load(project);
    all.retain(|kept| kept.id().starts_with(id));
    all
}

struct Branches {
    local: Vec<String>,
    all: Vec<String>,
    /// The default branch, here and as last seen on the server.
    default: Vec<String>,
}

impl Branches {
    fn read(project: &Project) -> io::Result<Self> {
        let args = [
            "for-each-ref",
            "--format=%(refname) %(symref)",
            "refs/heads",
            "refs/remotes",
        ];
        let text = git(&project.root, &args)?;
        let mut all = Vec::new();
        let mut server = None;
        for line in text.lines() {
            let (name, target) = line.split_once(' ').unwrap_or((line, ""));
            match target {
                "" => all.push(name.to_owned()),
                _ if name == "refs/remotes/origin/HEAD" => server = Some(target.to_owned()),
                _ => (),
            }
        }
        let has = |name: &String| all.contains(name);
        let usual = ["main", "master"];
        let server = server.or_else(|| {
            usual
                .map(|n| format!("refs/remotes/origin/{n}"))
                .into_iter()
                .find(has)
        });
        let here = match &server {
            Some(name) => Some(name.replacen("refs/remotes/origin/", "refs/heads/", 1)).filter(has),
            None => usual
                .map(|n| format!("refs/heads/{n}"))
                .into_iter()
                .find(has),
        };
        let local = |name: &String| name.strip_prefix("refs/heads/").map(str::to_owned);
        Ok(Self {
            local: all.iter().filter_map(local).collect(),
            default: server.into_iter().chain(here).collect(),
            all,
        })
    }

    fn exists(&self, name: &str) -> bool {
        self.local.iter().any(|branch| branch == name)
    }
}

/// Entries that are nowhere any more, although nobody closed them.
/// Called at the start of a session with the entries of this branch.
pub fn missing(project: &Project, here: &List) -> Vec<String> {
    if load(project).is_empty() {
        return Vec::new();
    }
    let mut lost = Vec::new();
    // Without an answer from Git, say nothing and change nothing.
    let _ = check(project, here, &mut lost);
    lost
}

fn check(project: &Project, here: &List, lost: &mut Vec<String>) -> io::Result<()> {
    let Some(path) = project.list_in_git() else {
        return Ok(());
    };
    let branches = Branches::read(project)?;
    let mut arrived = Vec::new();
    for branch in &branches.default {
        // The branch may have no list yet.
        let data = git(&project.root, &["show", &format!("{branch}:{path}")]).unwrap_or_default();
        arrived.extend(List::read(&data).rows.into_iter().map(|row| row.id));
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let current = project.branch();
    let before = load(project);
    let mut after = Vec::new();
    for mut kept in before.iter().cloned() {
        let id = kept.id();
        if arrived.contains(&id) || id.is_empty() {
            continue;
        }
        let safe = here.rows.iter().any(|row| row.id == id)
            || (branches.exists(&kept.branch) && current.as_ref() != Some(&kept.branch))
            || anywhere(project, &branches, &path, &kept)?;
        if safe {
            kept.gone = 0;
        } else {
            if kept.gone == 0 {
                kept.gone = now;
            }
            if settled(project, &branches, &kept, now) {
                lost.push(id);
            }
        }
        after.push(kept);
    }
    let changed =
        before.len() != after.len() || before.iter().zip(&after).any(|(a, b)| a.gone != b.gone);
    if changed {
        change(project, |all| {
            // Another command may have added one in the meantime.
            let known: Vec<_> = before.iter().map(Kept::id).collect();
            all.retain(|kept| !known.contains(&kept.id()));
            all.splice(0..0, after);
        });
    }
    Ok(())
}

/// The branch may live on under another name or only on the server, and
/// another worktree may hold the entry without a commit.
fn anywhere(project: &Project, branches: &Branches, path: &str, kept: &Kept) -> io::Result<bool> {
    let Some(row) = Row::parse(&kept.line) else {
        return Ok(false);
    };
    for folder in worktrees(project) {
        let list = store::read(&folder.join(path)).unwrap_or_default();
        if List::read(&list)
            .rows
            .iter()
            .any(|other| other.id == row.id)
        {
            return Ok(true);
        }
    }
    for some in branches.all.chunks(500) {
        let mut args = vec!["grep", "--quiet", "--fixed-strings", "-e", row.text()];
        args.extend(some.iter().map(String::as_str));
        args.extend(["--", path]);
        if git_finds(&project.root, &args)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn worktrees(project: &Project) -> Vec<PathBuf> {
    let Some(shared) = &project.shared else {
        return Vec::new();
    };
    let linked = fs::read_dir(shared.join("worktrees")).into_iter().flatten();
    let linked = linked.flatten().filter_map(|entry| {
        let git = fs::read_to_string(entry.path().join("gitdir")).ok()?;
        Some(PathBuf::from(git.trim()).parent()?.to_owned())
    });
    let main = shared.parent().map(PathBuf::from);
    main.into_iter().chain(linked).collect()
}

/// A branch is often deleted right after its merge, before this clone hears of
/// the merge. Wait for news from the server, but not for ever.
fn settled(project: &Project, branches: &Branches, kept: &Kept, now: u64) -> bool {
    let Some(server) = branches
        .default
        .iter()
        .find(|n| n.starts_with("refs/remotes/"))
    else {
        return true;
    };
    let news = project
        .shared
        .as_ref()
        .and_then(|dir| {
            fs::metadata(dir.join("logs").join(server))
                .ok()?
                .modified()
                .ok()
        })
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .is_some_and(|time| time.as_secs() > kept.gone);
    news || now.saturating_sub(kept.gone) > TWO_DAYS
}
