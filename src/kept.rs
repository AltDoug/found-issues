//! A copy of new entries in the clone's Git folder. It answers one question:
//! did this entry reach the default branch? The list itself always wins.
use crate::git::{git, git_quick};
use crate::list::id;
use crate::project::Project;
use crate::store;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const LIMIT: usize = 200;
const TWO_DAYS: u64 = 2 * 24 * 60 * 60;

#[derive(Clone, Deserialize, Serialize)]
pub struct Kept {
    /// A project can have several lists.
    pub list: String,
    pub branch: String,
    pub line: String,
    /// When the branch was first missing, in seconds.
    #[serde(default)]
    gone: u64,
}

impl Kept {
    fn id(&self) -> String {
        id(&self.line).unwrap_or_default()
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
    // Empty without a branch. It then counts as gone.
    add_for(project, line, &project.branch().unwrap_or_default());
}

pub fn add_for(project: &Project, line: &str, branch: &str) {
    let Some(list) = project.list_in_git() else {
        return;
    };
    let new = Kept {
        list,
        branch: branch.to_owned(),
        line: line.to_owned(),
        gone: 0,
    };
    change(project, |all| {
        all.retain(|kept| kept.id() != new.id() || kept.list != new.list);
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

pub struct Branches {
    pub all: Vec<String>,
    /// The default branch, as last seen on the server and here.
    pub default: Vec<String>,
}

impl Branches {
    pub fn read(project: &Project) -> io::Result<Self> {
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
        Ok(Self {
            default: server.into_iter().chain(here).collect(),
            all,
        })
    }
}

/// Entries that are nowhere any more, although nobody closed them.
/// Called at the start of a session.
pub fn missing(project: &Project) -> Vec<String> {
    let kept = load(project);
    if kept.is_empty() {
        return Vec::new();
    }
    // Without an answer from Git, say nothing and change nothing.
    check(project, &kept).unwrap_or_default()
}

/// The names of all entries in these versions of the list.
type Names = HashSet<(String, String)>;

fn check(project: &Project, before: &[Kept]) -> io::Result<Vec<String>> {
    let lists: BTreeSet<&str> = before.iter().map(|kept| &*kept.list).collect();
    let branches = Branches::read(project)?;
    let arrived = in_git(project, &branches.default, &lists)?;
    let is_in = |names: &Names, kept: &Kept| names.contains(&(kept.list.clone(), kept.id()));
    let mut after: Vec<_> = before.to_vec();
    after.retain(|kept| !is_in(&arrived, kept) && !kept.id().is_empty());
    // Another worktree may hold an entry without a commit.
    let mut names = Names::new();
    for folder in worktrees(project) {
        for list in &lists {
            let text = store::read(&folder.join(list)).unwrap_or_default();
            names.extend(ids(list, &text));
        }
    }
    if !after.iter().all(|kept| is_in(&names, kept)) {
        let mut all = branches.all.clone();
        all.extend(put_away(project));
        names.extend(in_git(project, &all, &lists)?);
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let mut lost = Vec::new();
    for kept in &mut after {
        if is_in(&names, kept) {
            kept.gone = 0;
            continue;
        }
        if kept.gone == 0 {
            kept.gone = now;
        }
        if settled(project, &branches, kept, now) {
            lost.push(kept.id());
        }
    }
    if !lost.is_empty() && partial(project) {
        return Ok(Vec::new());
    }
    let changed =
        before.len() != after.len() || before.iter().zip(&after).any(|(a, b)| a.gone != b.gone);
    if changed {
        change(project, |all| {
            // Another command may have added one in the meantime.
            let known = |new: &Kept| {
                let same = |old: &Kept| old.id() == new.id() && old.list == new.list;
                before.iter().any(same)
            };
            all.retain(|kept| !known(kept));
            all.splice(0..0, after);
        });
    }
    Ok(lost)
}

fn ids<'a>(list: &'a str, text: &'a str) -> impl Iterator<Item = (String, String)> + 'a {
    let ids = text.lines().filter_map(id);
    ids.map(|id| (list.to_owned(), id))
}

/// Many branches hold the same version of a list. Read each version once.
fn in_git(project: &Project, from: &[String], lists: &BTreeSet<&str>) -> io::Result<Names> {
    let asked: Vec<_> = from
        .iter()
        .flat_map(|name| lists.iter().map(move |list| (name, *list)))
        .collect();
    let question: String = asked
        .iter()
        .map(|(n, list)| format!("{n}:{list}\n"))
        .collect();
    if question.is_empty() {
        return Ok(Names::new());
    }
    let args = ["cat-file", "--batch-check=%(objectname)"];
    let answer = git_quick(&project.root, &args, &question)?;
    let mut versions = BTreeMap::new();
    for (line, (_, list)) in answer.lines().zip(&asked) {
        // A branch without this list answers "... missing".
        if line.bytes().all(|b| b.is_ascii_hexdigit()) {
            versions.insert(line, *list);
        }
    }
    let question: String = versions
        .keys()
        .map(|version| format!("{version}\n"))
        .collect();
    if question.is_empty() {
        return Ok(Names::new());
    }
    let answer = git_quick(&project.root, &["cat-file", "--batch"], &question)?;
    let mut names = Names::new();
    let mut list = "";
    for line in answer.lines() {
        // Each version starts with its name, its kind and its size.
        if let Some(new) = line.split_once(" blob ").and_then(|(v, _)| versions.get(v)) {
            list = new;
        }
        names.extend(ids(list, line));
    }
    Ok(names)
}

/// Every `git stash` of this clone. New files are in a commit of their own.
fn put_away(project: &Project) -> Vec<String> {
    let log = project
        .shared
        .as_ref()
        .map(|dir| dir.join("logs/refs/stash"));
    let log = log.and_then(|path| fs::read_to_string(path).ok());
    let names = log.unwrap_or_default();
    let names = names.lines().filter_map(|line| line.split(' ').nth(1));
    names
        .flat_map(|name| [name.to_owned(), format!("{name}^3")])
        .collect()
}

/// A clone without old file contents can't tell what is in other branches.
fn partial(project: &Project) -> bool {
    let args = ["config", "--get-regexp", r"^remote\..*\.promisor$"];
    git(&project.root, &args).is_ok()
}

fn worktrees(project: &Project) -> Vec<PathBuf> {
    let Some(shared) = &project.shared else {
        return Vec::new();
    };
    let linked = fs::read_dir(shared.join("worktrees")).into_iter().flatten();
    let linked = linked.flatten().filter_map(|entry| {
        let git = fs::read_to_string(entry.path().join("gitdir")).ok()?;
        // Git can write this path relative to its own folder.
        Some(entry.path().join(git.trim()).parent()?.to_owned())
    });
    let main = shared.parent().map(PathBuf::from);
    let here = [project.root.clone()].into_iter();
    here.chain(main).chain(linked).collect()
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
