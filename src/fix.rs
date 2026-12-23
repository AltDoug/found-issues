//! The way of a fix: start, fix agent, check agent, up to two corrections, ship.
//! Each answer names the next step, so that nobody has to remember the order.
use crate::commands::{self, title};
use crate::git::{git, git_far};
use crate::kept::Branches;
use crate::list::{List, Row};
use crate::name::me;
use crate::project::{slashes, Project};
use crate::settings::{unattended, Home, Settings};
use crate::work::{self, Answer, Stage, Word, Work};
use crate::{brief, invalid, ship, store};
use reader::parse::Status;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The first one and two corrections.
const TRIES: u8 = 3;

pub fn refuse(why: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, why)
}

pub fn run(args: &[String]) -> io::Result<String> {
    let mut words: Vec<_> = args.iter().map(String::as_str).collect();
    let mut flag = |name: &str| {
        let before = words.len();
        words.retain(|word| *word != name);
        words.len() < before
    };
    let (auto, apply) = (flag("--auto"), flag("--apply"));
    match (words.as_slice(), auto, apply) {
        ([], false, false) => status(),
        (["start", ids @ ..], _, false) if !ids.is_empty() => start(ids, auto),
        (["next", id], false, false) => next(id, None),
        (["next", id, word, text], false, false) => next(id, Some((word, text))),
        (["ship", id], false, _) => ship::ship(id, apply),
        (["stop", id], false, false) => stop(id),
        _ => Err(invalid()),
    }
}

// ---- start

/// Where the fix begins: the default branch as the server has it, and as this
/// clone has it if there is no server.
fn base(project: &Project) -> io::Result<(String, String)> {
    let remotes = git(&project.root, &["remote"])?;
    let server = remotes.lines().any(|name| name == "origin");
    if server {
        // An old copy would repeat what others have already solved. Without a
        // connection the last known state has to do.
        let args = ["fetch", "--quiet", "origin"];
        let _ = git_far(&project.root, &args, Duration::from_secs(30));
        // Not every clone knows which branch is the default one there.
        let known = ["symbolic-ref", "--quiet", "refs/remotes/origin/HEAD"];
        if git(&project.root, &known).is_err() {
            let args = ["remote", "set-head", "origin", "--auto"];
            let _ = git_far(&project.root, &args, Duration::from_secs(30));
        }
    }
    let mut known = Branches::read(project)?.default;
    known.retain(|name| !server || name.starts_with("refs/remotes/"));
    let name = match (known.first(), project.branch()) {
        (Some(name), _) => name.clone(),
        // The user's own branch can hold work that nobody has seen yet.
        _ if server => {
            return Err(refuse(
                "the server did not say which branch is the default one. Check the connection, or set it: git remote set-head origin NAME".into(),
            ))
        }
        (None, Some(branch)) => format!("refs/heads/{branch}"),
        (None, None) => return Err(refuse("there is no branch to start from".into())),
    };
    let commit = format!("{name}^{{commit}}");
    let commit = git(
        &project.root,
        &["rev-parse", "--verify", "--quiet", &commit],
    )
    .map_err(|_| refuse("this project has no commit yet".into()))?;
    let target = name
        .trim_start_matches("refs/heads/")
        .trim_start_matches("refs/remotes/origin/");
    Ok((target.to_owned(), commit))
}

/// The lines around the cited one have to be the same where the fix begins.
/// Otherwise the problem belongs to work that has not been merged yet.
fn same_code(project: &Project, row: &Row, base: &str) -> io::Result<bool> {
    let Some(path) = row.entry.summary_path else {
        return Ok(true);
    };
    let file = project.base.join(path);
    let Ok(here) = fs::read_to_string(&file) else {
        // A topic, a folder or not there any more. The agent will see.
        return Ok(true);
    };
    let Ok(inside) = file.strip_prefix(&project.root) else {
        return Ok(true);
    };
    let name = format!("{base}:{}", slashes(inside));
    let Ok(there) = git(&project.root, &["show", &name]) else {
        return Ok(false);
    };
    let Some(line) = row.entry.line else {
        return Ok(true);
    };
    let (here, there): (Vec<_>, Vec<_>) = (here.lines().collect(), there.lines().collect());
    let at = (line as usize).saturating_sub(1);
    let end = (at + 2).min(here.len());
    let part = &here[at.saturating_sub(1).min(end)..end];
    Ok(part.is_empty() || there.windows(part.len()).any(|lines| lines == part))
}

fn start(ids: &[&str], auto: bool) -> io::Result<String> {
    let project = Project::find(Path::new("."))?;
    project.writable()?;
    let shared = work::shared(&project)?;
    if work::is_copy(&project.root) {
        return Err(refuse(
            "this is the copy of another fix. Start from the project itself".into(),
        ));
    }
    let settings = Settings::load(Some(shared))?;
    let running = work::all(&project);
    if auto {
        allowed(&settings, &running)?;
    }
    let data = store::read(&project.list)?;
    let list = List::read(&data);
    let mut rows: Vec<&Row> = Vec::new();
    let mut tried = None;
    for id in ids {
        let row = commands::pick(&list, id, |row| row.entry.status != Status::Fixed)?;
        let row = row.ok_or_else(|| commands::no_entry(&project, id))?;
        free(&project, &running, row, auto)?;
        let earlier = running.iter().find(|work| work.ids.contains(&row.id));
        tried = tried.or(earlier.and_then(|work| work.tried.clone()));
        if let Some(why) = auto.then(|| waits(&project, &running, row)).flatten() {
            return Err(refuse(format!(
                "{} is not fixed by itself: {why}. The user decides",
                list.short(row)
            )));
        }
        if row.asks() {
            return Err(refuse(format!(
                "{} waits for the user's word: {}",
                list.short(row),
                row.entry.decide.or(row.entry.hold).unwrap_or_default()
            )));
        }
        if !rows.iter().any(|other| other.id == row.id) {
            rows.push(row);
        }
    }
    let (target, base) = base(&project)?;
    let known = project.list_in_git().map(|path| format!("{base}:{path}"));
    let known = known.and_then(|name| git(&project.root, &["show", &name]).ok());
    let known = known.unwrap_or_default();
    let known = List::read(&known);
    for row in &rows {
        let solved = known.rows.iter().find(|other| other.id == row.id);
        if solved.is_some_and(|other| other.entry.status == Status::Fixed) {
            return Err(refuse(format!(
                "{} is already solved on {target}. Bring that into this branch",
                list.short(row)
            )));
        }
        if !same_code(&project, row, &base)? {
            return Err(refuse(format!(
                "{}: this code is not on {target} yet, or is different there. Fix it in the branch it belongs to, or wait until that is merged",
                list.short(row)
            )));
        }
    }
    let mut work = Work::new(&project, &rows, (target, base), auto);
    work.find_branch_name(&Branches::read(&project)?.all);
    // Git throws commits without a branch away after some weeks.
    work.tried =
        tried.filter(|(commit, _)| git(&project.root, &["cat-file", "-e", commit]).is_ok());
    // Nothing can refuse the new try any more, so forget the old ones.
    let again = |old: &&Work| rows.iter().any(|row| old.ids.contains(&row.id));
    for old in running.iter().filter(again) {
        old.delete(&project)?;
    }
    if auto {
        // Two sessions can get here together. Look and reserve in one step.
        Today::change(&project, |today| {
            allowed(&settings, &work::all(&project))?;
            today.count(settings.daily())?;
            work.claim(&project)
        })?;
    } else {
        work.claim(&project)?;
    }
    if let Err(e) = copy(&project, &work) {
        work.clean(&project, true);
        let _ = work.delete(&project);
        if auto {
            let _ = Today::change(&project, |today| {
                today.fixes = today.fixes.saturating_sub(1);
                Ok(())
            });
        }
        return Err(e);
    }
    work.save(&project)?;
    Ok(format!(
        "Reserved {}. The agent gets a copy of the project, so the user's files stay as they are.\n{}",
        work.all(),
        brief::fixer(&work, &settings)
    ))
}

/// What an automatic fix needs on top.
fn allowed(settings: &Settings, running: &[Work]) -> io::Result<()> {
    if !settings.on("auto-fix") {
        return Err(refuse("Auto-fix is off in this project".into()));
    }
    if unattended() {
        return Err(refuse(
            "nobody is here to look after an automatic fix".into(),
        ));
    }
    let busy = |work: &&Work| work.running() && !work.stale();
    match running.iter().find(busy) {
        Some(work) => Err(refuse(format!(
            "{} is being fixed. One at a time",
            work.all()
        ))),
        None => Ok(()),
    }
}

/// Why an issue waits for the user although Auto-fix is on.
fn waits(project: &Project, all: &[Work], row: &Row) -> Option<String> {
    let file = row.entry.summary_path?;
    let inside = project.base.join(file);
    let inside = slashes(inside.strip_prefix(&project.root).ok()?);
    let noticed = Today::load(project).noticed;
    if noticed.iter().any(|text| text.contains(file)) {
        return Some("a fix agent noticed it, and a fix never starts another fix".into());
    }
    all.iter().find_map(|work| {
        let open = work.stage == Stage::Shipped && work.changes(&inside);
        (open && !arrived(project, work)).then(|| {
            format!(
                "the change for {} is in the same file and not merged yet",
                work.all()
            )
        })
    })
}

/// Whether the default branch has this fix, as far as this clone knows. The
/// closed entries say so. With a private list the changed files have to.
fn arrived(project: &Project, work: &Work) -> bool {
    let branches = Branches::read(project).map(|branches| branches.default);
    let mut branches = branches.unwrap_or_default().into_iter();
    let Some((list, _)) = work.travels(project) else {
        return branches.any(|branch| work.is_in(project, &branch));
    };
    let lists =
        branches.filter_map(|name| git(&project.root, &["show", &format!("{name}:{list}")]).ok());
    lists.into_iter().any(|text| {
        let list = List::read(&text);
        let mut ids = work.ids.iter();
        ids.all(|id| {
            let mut rows = list.rows.iter();
            rows.any(|row| row.id == *id && row.entry.status == Status::Fixed)
        })
    })
}

/// Nobody else has it, and no pull request already solves it.
fn free(project: &Project, running: &[Work], row: &Row, auto: bool) -> io::Result<()> {
    let id = &row.id[..4];
    let mine = |work: &&Work| work.ids.contains(&row.id);
    let mut rejected = false;
    // Version 3 wrote down which pull request solves an entry.
    let open = |pull: &&str| ship::state(project, pull).as_deref() == Some("OPEN");
    if let Some(pull) = row.tag("PR").filter(open) {
        return Err(refuse(format!(
            "according to the list, {pull} solves {id} and is still open. Merge or close it first"
        )));
    }
    if let Some(work) = running.iter().find(mine) {
        match (work.stage, &work.url) {
            (Stage::Failed, _) if auto => {
                return Err(refuse(format!("{id} was tried before without success")));
            }
            (Stage::Shipped, Some(url)) if !ship::rejected(project, url) => {
                return Err(refuse(format!("{id} is already solved in {url}")));
            }
            (Stage::Failed | Stage::Shipped, _) => (),
            _ => {
                return Err(refuse(format!(
                    "{id} is being fixed right now. Its next step: {0} fix next {1}. To give it up: {0} fix stop {1}",
                    me(),
                    work.short()
                )))
            }
        }
        rejected = true;
    }
    let uses = |work: &&Work| work.running() && work.is_named(id);
    if let Some(work) = running.iter().find(uses).filter(|_| !rejected) {
        return Err(refuse(format!(
            "the fix for {} still uses its copy. Finish that first",
            work.all()
        )));
    }
    let branches = Branches::read(project)?;
    let end = format!("-{id}");
    let other = branches.all.iter().find(|name| name.ends_with(&end));
    match other.filter(|_| !rejected) {
        Some(name) => Err(refuse(format!(
            "there is already a branch for {id}: {}. Go on there, or delete it first",
            name.trim_start_matches("refs/heads/")
                .trim_start_matches("refs/remotes/")
        ))),
        None => Ok(()),
    }
}

/// What counts for one day only.
#[derive(Default, Deserialize, Serialize)]
struct Today {
    day: String,
    /// Automatic fixes.
    fixes: usize,
    /// What the agents noticed next to their issue.
    noticed: Vec<String>,
}

impl Today {
    fn read(text: &str) -> Self {
        let known: Self = serde_json::from_str(text).unwrap_or_default();
        let day = commands::today();
        match known.day == day {
            true => known,
            false => Self {
                day,
                ..Self::default()
            },
        }
    }

    /// Why no more automatic fixes begin today.
    fn full(&self, limit: Option<usize>) -> Option<String> {
        let limit = limit.filter(|limit| self.fixes >= *limit)?;
        Some(format!(
            "the daily limit of {limit} for automatic fixes is reached. The issue stays in the list. The user can change the limit in the settings"
        ))
    }

    fn count(&mut self, limit: Option<usize>) -> io::Result<()> {
        if let Some(why) = self.full(limit) {
            return Err(refuse(why));
        }
        self.fixes += 1;
        Ok(())
    }

    fn load(project: &Project) -> Self {
        let text = Self::file(project).and_then(|path| store::read(&path));
        Self::read(&text.unwrap_or_default())
    }

    fn file(project: &Project) -> io::Result<PathBuf> {
        Ok(work::shared(project)?.join("found-issues/today.json"))
    }

    fn change(project: &Project, edit: impl FnOnce(&mut Self) -> io::Result<()>) -> io::Result<()> {
        store::update(&Self::file(project)?, "", |old| {
            let mut today = Self::read(old);
            edit(&mut today)?;
            Ok((serde_json::to_string(&today)?, ()))
        })
    }
}

fn copy(project: &Project, work: &Work) -> io::Result<()> {
    hide_copies(project);
    let folder = work.folder.to_string_lossy();
    let mut args = vec!["worktree", "add", "--quiet", "--no-track"];
    args.extend(["-b", &work.branch, &folder, &work.base]);
    git_far(&project.root, &args, Duration::from_secs(300)).map(drop)
}

/// Copies must not show up as new files of the project. This rule stays on
/// this computer.
fn hide_copies(project: &Project) {
    let Some(shared) = &project.shared else {
        return;
    };
    let rule = format!("{}*/", work::COPIES);
    let _ = store::update(&shared.join("info/exclude"), "", |old| {
        if old.lines().any(|line| line == rule) {
            return Ok((old.to_owned(), ()));
        }
        let end = match old {
            "" => "",
            old if old.ends_with('\n') => "",
            _ => "\n",
        };
        Ok((format!("{old}{end}{rule}\n"), ()))
    });
}

// ---- next

/// One step on, with everything it needs at hand.
struct Step<'a> {
    project: &'a Project,
    work: Work,
    settings: Settings,
    /// What to tell the session, line by line.
    lines: Vec<String>,
}

fn next(id: &str, said: Option<(&str, &str)>) -> io::Result<String> {
    let project = &work::here()?;
    let work = work::find(project, id)?;
    let said = said
        .map(|(word, text)| told(&work, word, text))
        .transpose()?;
    let mut step = Step {
        project,
        work,
        settings: Settings::load(project.shared.as_deref())?,
        lines: Vec::new(),
    };
    match step.work.stage {
        Stage::Fixing => step.after_fixer(said)?,
        Stage::Checking => step.after_checker(said)?,
        Stage::Passed => step.lines.push(passed(&step.work)),
        _ => {
            let line = format!("{} {}", step.work.all(), state(&step.work));
            step.lines.push(line);
        }
    }
    Ok(step.lines.join("\n"))
}

/// The session passes on what an agent said, because the host didn't.
fn told(work: &Work, word: &str, text: &str) -> io::Result<Answer> {
    let word = word.to_uppercase();
    let lines = work
        .ids
        .iter()
        .map(|id| format!("{word} {}: {text}", &id[..4]));
    let answer = Answer::read(&lines.collect::<Vec<_>>().join("\n"), &work.ids);
    if answer.words.is_empty() {
        return Err(refuse("use one of: gone, ask, blocked, pass, fix".into()));
    }
    Ok(Answer {
        text: text.to_owned(),
        ..answer
    })
}

fn with(answer: &Answer, wanted: Word) -> Vec<(String, String)> {
    let words = answer.words.iter().filter(|(_, (word, _))| *word == wanted);
    words
        .map(|(id, (_, more))| (id.clone(), more.clone()))
        .collect()
}

fn dirty(folder: &Path, untracked: bool) -> io::Result<String> {
    let kind = if untracked { "normal" } else { "no" };
    let args = [
        "status",
        "--porcelain",
        &format!("--untracked-files={kind}"),
    ];
    git(folder, &args)
}

impl Step<'_> {
    fn end(&mut self, branch: bool) -> io::Result<()> {
        self.work.clean(self.project, branch);
        self.work.delete(self.project)
    }

    /// The commit to judge, and what it changes. The list is not the agent's.
    fn change(&mut self) -> io::Result<(String, String)> {
        let (project, work) = (self.project, &self.work);
        let mut head = work.head(project)?;
        if let (Some(list), true) = (&work.list, Work::has(&work.folder)) {
            let args = ["diff", "--quiet", &work.base, &head, "--", list];
            if git(&project.root, &args).is_err() {
                let known = git(&work.folder, &["checkout", &work.base, "--", list]);
                if known.is_err() {
                    git(&work.folder, &["rm", "--quiet", "--force", "--", list])?;
                }
                let args = ["commit", "--quiet", "-m", "Leave the list of issues alone"];
                git_far(&work.folder, &args, ship::PATIENCE)?;
                head = work.head(project)?;
            }
        }
        let change = work.change(project, &head)?;
        Ok((head, change))
    }

    fn after_fixer(&mut self, said: Option<Answer>) -> io::Result<()> {
        if let Some(answer) = said {
            self.work.note(&answer);
            self.work.fixer = Some(answer);
        }
        if !Work::has(&self.work.folder) {
            return Err(refuse(format!(
                "the copy for {0} is gone. Start again: {1} fix stop {0}",
                self.work.short(),
                me()
            )));
        }
        let open = dirty(&self.work.folder, false)?;
        if !open.is_empty() {
            return Err(refuse(format!(
                "the copy has changes without a commit:\n{open}\nIf the agent is still working, wait. Otherwise let it commit or undo them, then run this again"
            )));
        }
        let (head, change) = self.change()?;
        let answer = self.work.fixer.clone().unwrap_or_default();
        for (id, why) in with(&answer, Word::Blocked) {
            self.lines.push(format!(
                "{} could not be done here: {why}\nIt stays open, and this does not count as an attempt.",
                &id[..4]
            ));
            self.work.drop(&id);
        }
        if self.work.ids.is_empty() {
            return self.end(true);
        }
        let explained = |id: &String| matches!(answer.word(id), Some(Word::Gone | Word::Ask));
        if change.is_empty() && !self.work.ids.iter().all(explained) {
            return Err(refuse(format!(
                "there is no commit on {} yet. If the agent ended with GONE, ASK or BLOCKED, pass that on: {} fix next {} gone|ask|blocked 'what it said'. Otherwise start it again.\n\n{}",
                self.work.branch,
                me(),
                self.work.short(),
                brief::fixer(&self.work, &self.settings)
            )));
        }
        let known = |old: &Answer| old.change.as_ref() == Some(&change);
        if self.work.checker.as_ref().is_some_and(known) {
            let all = self.work.ids.clone();
            return self.give_up(&all, "the objection was not corrected");
        }
        self.check(&head, !change.is_empty())
    }

    /// Give the check agent a fresh copy at the commit it has to judge.
    fn check(&mut self, head: &str, changed: bool) -> io::Result<()> {
        let root = &self.project.root;
        let folder = self.work.second();
        let path = folder.to_string_lossy();
        if folder.exists() {
            git(root, &["worktree", "remove", "--force", "--force", &path])?;
        }
        let args = ["worktree", "add", "--quiet", "--detach", &path, head];
        git_far(root, &args, Duration::from_secs(300))?;
        self.work.stage = Stage::Checking;
        self.work.checker = None;
        self.work.save(self.project)?;
        self.lines
            .push(brief::checker(&self.work, &self.settings, changed));
        Ok(())
    }

    fn after_checker(&mut self, said: Option<Answer>) -> io::Result<()> {
        let (head, change) = self.change()?;
        let changed = !change.is_empty();
        let seen = self.work.checker.as_ref().filter(|known| known.witnessed);
        let seen = seen.filter(|known| known.change.as_ref() == Some(&change));
        if let (Some(known), Some(said)) = (seen, &said) {
            let word = |answer: &Answer| -> Vec<Word> {
                answer.words.values().map(|(word, _)| *word).collect()
            };
            if !known.words.is_empty() && word(known) != word(said) {
                return Err(refuse(format!(
                    "the check agent itself said something else. Go on without a verdict of your own: {} fix next {}\n\n{}",
                    me(),
                    self.work.short(),
                    known.text
                )));
            }
        }
        let said = said.filter(|_| seen.is_none_or(|known| known.words.is_empty()));
        if let Some(answer) = said {
            self.work.note(&answer);
            self.work.checker = Some(Answer {
                change: Some(change.clone()),
                ..answer
            });
        }
        let answer = self.work.checker.clone().unwrap_or_default();
        if answer.change.as_ref().is_some_and(|seen| *seen != change) {
            self.lines
                .push("The change is newer than the check. It needs another one.".into());
            return self.check(&head, changed);
        }
        if let Some(id) = self.work.ids.iter().find(|id| answer.word(id).is_none()) {
            return Err(refuse(format!(
                "there is no verdict for {} yet. If the check agent gave one, pass it on: {} fix next {} pass|fix|ask 'what it said'. Otherwise start it again.\n\n{}",
                &id[..4],
                me(),
                self.work.short(),
                brief::checker(&self.work, &self.settings, changed)
            )));
        }
        let claims = self.work.fixer.clone().unwrap_or_default();
        let mut wrong = with(&answer, Word::Fix);
        // Two agents say that a person has to decide. That is an answer.
        let mut choice = with(&answer, Word::Ask);
        choice.retain(|(id, _)| claims.word(id) != Some(Word::Ask));
        if self.work.ids.len() > 1 {
            wrong.append(&mut choice);
        }
        if let Some((_, why)) = wrong.first().cloned() {
            if self.work.round == TRIES {
                let ids: Vec<_> = wrong.into_iter().map(|(id, _)| id).collect();
                return self.give_up(&ids, &why);
            }
            self.work.round += 1;
            self.work.stage = Stage::Fixing;
            self.work.fixer = None;
            self.work.save(self.project)?;
            self.lines.push("The check agent objected.".into());
            self.lines.push(brief::fixer(&self.work, &self.settings));
            return Ok(());
        }
        let here = self.here()?;
        for (id, question) in choice.into_iter().chain(with(&claims, Word::Ask)) {
            self.lines.push(commands::ask_in(&here, &id, &question)?);
            self.lines.push(format!("The question: {question}"));
            self.work.drop(&id);
        }
        if changed && self.work.ids.is_empty() {
            self.lines.push(
                "What the agent tried is not published and gone. Start again when the user has answered.".into(),
            );
        }
        if !changed {
            for (id, why) in with(&claims, Word::Gone) {
                let closed = commands::close_in(&here, &[&id], Some(&why), false);
                self.lines.push(match closed {
                    Ok(answer) => format!("Already solved: {why}\n{answer}"),
                    Err(e) => format!("{} seems solved: {why}\n{e}", &id[..4]),
                });
            }
        }
        self.also_seen();
        if !changed || self.work.ids.is_empty() {
            return self.end(true);
        }
        self.work.stage = Stage::Passed;
        self.work.passed = Some(head);
        self.work.save(self.project)?;
        self.lines.push(passed(&self.work));
        Ok(())
    }

    /// The list where somebody asked for this fix.
    fn here(&self) -> io::Result<Project> {
        Project::find(&self.work.origin).or_else(|_| Project::find(Path::new(".")))
    }

    fn also_seen(&mut self) {
        let answers = [&self.work.fixer, &self.work.checker];
        let seen = answers.into_iter().flatten().filter_map(Answer::also_seen);
        let seen: Vec<_> = seen.map(str::to_owned).collect();
        if !seen.is_empty() {
            let _ = Today::change(self.project, |today| {
                today.noticed.extend(seen.iter().cloned());
                Ok(())
            });
            self.lines.push(format!(
                "The agents also noticed this. Record what is real and new with `{} log`:\n{}",
                me(),
                seen.join("\n")
            ));
        }
    }

    /// These issues had all their tries. The others are free again.
    fn give_up(&mut self, ids: &[String], why: &str) -> io::Result<()> {
        let others: Vec<_> = self
            .work
            .ids
            .iter()
            .filter(|id| !ids.contains(id))
            .cloned()
            .collect();
        let said = self.work.checker.as_ref().map(|answer| answer.text.clone());
        self.work.tried = self.work.head(self.project).ok().zip(said);
        self.end(true)?;
        for id in &others {
            self.work.drop(id);
        }
        self.work.rename();
        self.work.stage = Stage::Failed;
        self.work.save(self.project)?;
        self.lines.push(format!(
            "Try {TRIES} did not pass either: {why}\n{} stays open. Tell the user what is missing. It is not tried again by itself. If the user wants another try, it goes on from this one: {} fix start {}",
            self.work.all(),
            me(),
            self.work.all().replace(',', "")
        ));
        if !others.is_empty() {
            let short: Vec<_> = others.iter().map(|id| &id[..4]).collect();
            self.lines.push(format!(
                "There was no objection to the others. Start them again: {} fix start {}",
                me(),
                short.join(" ")
            ));
        }
        Ok(())
    }
}

fn passed(work: &Work) -> String {
    format!(
        "The check agent passed the change for {}. The last step opens the pull request, or asks the user where there can be none. Don't bring the change into their files yourself. Run: {} fix ship {}",
        work.all(),
        me(),
        work.short()
    )
}

// ---- stop and status

fn stop(id: &str) -> io::Result<String> {
    let project = work::here()?;
    let work = work::find(&project, id)?;
    work.clean(&project, work.running());
    work.delete(&project)?;
    Ok(match &work.url {
        Some(url) => format!("Forgotten {}. The pull request stays: {url}", work.all()),
        None => format!(
            "Stopped {}. Its copies are gone. The issue is still open.",
            work.all()
        ),
    })
}

/// One line for each fix on its way.
fn status() -> io::Result<String> {
    let project = work::here()?;
    let all = work::all(&project);
    if all.is_empty() {
        return Ok("No fix is on its way.".into());
    }
    let lines = all.iter().flat_map(|work| {
        let rows = work.lines.iter().filter_map(|line| Row::parse(line));
        rows.map(|row| format!("{}  {} {}", &row.id[..4], state(work), title(&row)))
    });
    Ok(lines.collect::<Vec<_>>().join("\n"))
}

pub fn state(work: &Work) -> String {
    match (work.stage, &work.url) {
        (Stage::Fixing, _) => "[being fixed]".into(),
        (Stage::Checking, _) => "[being checked]".into(),
        (Stage::Passed, _) => "[checked, not published]".into(),
        (Stage::Shipped, Some(url)) => format!("[solved in {url}]"),
        (Stage::Shipped, None) => "[solved]".into(),
        (Stage::Failed, _) => "[tried without success]".into(),
    }
}

/// Entries that didn't travel with their pull request close when it has arrived.
pub fn close_arrived(project: &Project) {
    for work in work::all(project) {
        let ours = work.list == project.list_in_git();
        let open = work.stage == Stage::Shipped && ours && work.travels(project).is_none();
        if !open || !arrived(project, &work) {
            continue;
        }
        // Somebody merged it, also if it is critical.
        let close =
            |id: &String, by_user| commands::close_in(project, &[id], work.url.as_deref(), by_user);
        let mut ids = work.ids.iter();
        if ids.all(|id| close(id, false).or_else(|_| close(id, true)).is_ok()) {
            let _ = work.delete(project);
        }
    }
}

/// What is known about the issues of this list. Work whose issues are all
/// closed is finished.
pub fn states(project: &Project, list: &List) -> BTreeMap<String, String> {
    let mut states = BTreeMap::new();
    for work in work::all(project) {
        let closed = |id: &String| {
            let mut rows = list.rows.iter();
            rows.any(|row| row.id == *id && row.entry.status == Status::Fixed)
        };
        if !work.running() && work.ids.iter().all(closed) {
            let _ = work.delete(project);
            continue;
        }
        for id in &work.ids {
            states.insert(id.clone(), state(&work));
        }
    }
    states
}

// ---- what happens by itself

/// One of our agents has ended. Remember what it said. If something is
/// missing, the answer is what it still has to do.
pub fn ended(kind: &str, text: &str, cwd: &Path) -> io::Result<Option<String>> {
    let project = Project::find(cwd)?;
    let mut open = work::all(&project);
    open.retain(|work| match kind {
        "fixer" => work.stage == Stage::Fixing,
        "checker" => work.stage == Stage::Checking,
        // Any other agent counts only if it answers for every issue.
        _ => {
            let answer = Answer::read(text, &work.ids);
            let fits = |id: &String| match (work.stage, answer.word(id)) {
                (Stage::Checking, Some(word)) => {
                    matches!(word, Word::Pass | Word::Fix | Word::Ask)
                }
                (Stage::Fixing, Some(word)) => !matches!(word, Word::Pass | Word::Fix),
                _ => false,
            };
            work.ids.iter().all(fits) && text.contains(work.short())
        }
    });
    let words: Vec<_> = text.split(|c: char| !c.is_ascii_alphanumeric()).collect();
    let named = |work: &&Work| {
        let mut ids = work.ids.iter();
        ids.any(|id| {
            words
                .iter()
                .any(|word| word.len() > 3 && id.starts_with(word))
        })
    };
    let mut work = match (open.iter().find(named), open.as_slice()) {
        (Some(work), _) => work.clone(),
        (None, [only]) => only.clone(),
        _ => return Ok(None),
    };
    let copy = match work.stage {
        Stage::Checking => work.second(),
        _ => work.folder.clone(),
    };
    if !Work::has(&copy) {
        return Ok(None);
    }
    let mut answer = Answer::read(text, &work.ids);
    // Without a name it could be any agent that writes these words.
    answer.witnessed = !kind.is_empty();
    work.note(&answer);
    let missing: Vec<_> = work
        .ids
        .iter()
        .filter(|id| answer.word(id).is_none())
        .map(|id| &id[..4])
        .collect();
    let mut more = None;
    if work.stage == Stage::Checking {
        if !missing.is_empty() {
            more = Some(format!(
                "Your verdict is missing for: {}. Begin your last message with one line per issue: PASS, FIX or ASK, then the ID.",
                missing.join(", ")
            ));
        }
        // What this agent saw is the commit in its own copy.
        let seen = git(&copy, &["rev-parse", "HEAD"])?;
        answer.change = Some(work.change(&project, &seen)?);
        work.checker = Some(answer);
    } else {
        let left = dirty(&copy, true)?;
        if !left.is_empty() {
            more = Some(format!(
                "Your copy still has changes without a commit:\n{left}\nCommit what belongs to the fix, undo or delete the rest, and repeat your report."
            ));
        } else if !missing.is_empty() && work.head(&project)? == work.base {
            more = Some(format!(
                "There is no commit and no answer for: {}. Commit your change, or begin your last message with GONE, ASK or BLOCKED, then the ID and the reason.",
                missing.join(", ")
            ));
        }
        work.fixer = Some(answer);
    }
    work.save(&project)?;
    Ok(more)
}

/// What `log` adds if new issues are fixed by themselves.
pub fn offer(project: &Project, id: &str, raw: &str) -> Option<String> {
    let settings = Settings::load(project.shared.as_deref()).ok()?;
    let row = Row::parse(raw)?;
    let all = work::all(project);
    let fits = project.home != Home::Off
        && project.shared.is_some()
        && !row.entry.critical
        && !work::is_copy(&project.root)
        && allowed(&settings, &all).is_ok()
        && waits(project, &all, &row).is_none();
    if !fits {
        return None;
    }
    Some(match Today::load(project).full(settings.daily()) {
        Some(why) => format!("Auto-fix is on, but {why}."),
        None => format!(
            "Auto-fix is on. In the main session, start it now and go on with your work: {} fix start {id} --auto\nIn a subagent, name {id} in your report instead.",
            me()
        ),
    })
}
