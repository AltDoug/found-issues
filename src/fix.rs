//! The way of a fix: start, fix agent, check agent, up to two corrections, ship.
//! Each answer names the next step, so that nobody has to remember the order.
use crate::commands::{self, clean, title};
use crate::git::{git, git_far};
use crate::kept::Branches;
use crate::list::{List, Row};
use crate::name::me;
use crate::observe::content;
use crate::project::{real, slashes, Project};
use crate::pulls::{self, Now, Pulls};
use crate::settings::Settings;
use crate::work::{self, Answer, Helper, Stage, Word, Work};
use crate::{answers, brief, invalid, ship, store, turn};
use reader::parse::Status;
use std::collections::BTreeMap;
use std::io;
use std::path::Path;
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
        (["next", id], false, false) => next(id, None).map(and_then),
        (["next", id, word, text], false, false) => next(id, Some((word, text))).map(and_then),
        (["ship", id], false, _) => ship::ship(id, apply).map(and_then),
        (["stop", id], false, false) => stop(id),
        _ => Err(invalid()),
    }
}

/// Automatic fixes go one by one.
fn and_then(said: String) -> String {
    let project = Project::find(Path::new(".")).ok();
    match project.and_then(|project| turn::next(&project)) {
        Some(more) => format!("{said}\n{more}"),
        None => said,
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
    // An entry can name any path, also one that leads out of the project.
    let ours = real(&file).ok().filter(|it| it.starts_with(&project.root));
    let here = ours.and_then(|path| String::from_utf8(content(&path)?).ok());
    let Some(here) = here else {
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

type Tried = Option<(String, String)>;

/// The issues to start, and what an earlier try left behind.
fn pick<'l, 'a>(
    project: &Project,
    list: &'l List<'a>,
    running: &[Work],
    ids: &[&str],
    auto: bool,
) -> io::Result<(Vec<&'l Row<'a>>, Tried)> {
    let mut rows: Vec<&'l Row<'a>> = Vec::new();
    let mut tried = None;
    for id in ids {
        let row = commands::pick(list, id, |row| row.entry.status != Status::Fixed)?;
        let row = row.ok_or_else(|| commands::no_entry(project, id))?;
        free(project, running, row, auto)?;
        let earlier = running.iter().find(|work| work.ids.contains(&row.id));
        tried = tried.or(earlier.and_then(|work| work.tried.clone()));
        if auto && turn::noticed(project, row) {
            return Err(refuse(format!(
                "{} is not fixed by itself: a fix agent noticed it, and a fix never starts another fix. The user decides",
                list.short(row)
            )));
        }
        if row.asks() {
            return Err(refuse(format!(
                "{} waits for the user's word: {}",
                list.short(row),
                clean(row.entry.decide.or(row.entry.hold).unwrap_or_default())
            )));
        }
        if !rows.iter().any(|other| other.id == row.id) {
            rows.push(row);
        }
    }
    Ok((rows, tried))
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
        turn::allowed(&settings)?;
    }
    let data = store::read(&project.list)?;
    let list = List::read(&data);
    let picked = pick(&project, &list, &running, ids, auto);
    // Whatever comes of it, these have had their turn.
    turn::leave(&project, ids);
    let (rows, tried) = picked?;
    if let Some(row) = rows
        .iter()
        .find(|row| auto && answers::unknown(&project, row))
    {
        // It goes on when they have.
        turn::wait(
            &project,
            &rows.iter().map(|row| &row.id).collect::<Vec<_>>(),
        );
        return Err(refuse(format!(
            "{0} is not fixed by itself yet: the list has an answer for it that the user did not give in this clone. Show it to them, and if it is right: {1} answer {0} 'the answer'",
            list.short(row),
            me()
        )));
    }
    let later = |why: String| {
        turn::wait(
            &project,
            &rows.iter().map(|row| &row.id).collect::<Vec<_>>(),
        );
        refuse(format!("{why}. Auto-fix takes this issue later"))
    };
    let (target, base) = base(&project)?;
    if auto {
        turn::settle(&project, &rows);
        let running = work::all(&project);
        let held = |row: &&Row| turn::held(&project, &settings, &running, row);
        if let Some(why) = rows.iter().find_map(held) {
            return Err(later(why));
        }
    }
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
    work::stays_inside(&work.folder)?;
    // Git throws commits without a branch away after some weeks.
    work.tried =
        tried.filter(|(commit, _)| git(&project.root, &["cat-file", "-e", commit]).is_ok());
    // The fetch took its time, and another session can have begun meanwhile.
    let mut old = work::all(&project);
    old.retain(|old| rows.iter().any(|row| old.ids.contains(&row.id)));
    if let Some(work) = old.iter().find(|work| work.running()) {
        return Err(refuse(format!(
            "another session has just started {}",
            work.all()
        )));
    }
    if auto {
        turn::take(&project, &settings, &work).map_err(|e| later(e.to_string()))?;
    } else {
        work.claim(&project)?;
    }
    // Nothing can refuse the new try any more, so forget the old ones.
    for old in old.iter().filter(|old| !work.replaces(old)) {
        old.delete(&project)?;
    }
    if let Err(e) = copy(&project, &work) {
        work.clean(&project, true);
        let _ = work.delete(&project);
        // What an earlier try left is still needed.
        for old in &old {
            let _ = old.claim(&project);
        }
        if auto {
            turn::give_back(&project);
            turn::wait(&project, &work.ids.iter().collect::<Vec<_>>());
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

/// Whether the default branch has this fix, as far as this clone knows. The
/// closed entries say so. With a private list the changed files have to.
pub fn arrived(project: &Project, work: &Work) -> bool {
    let branches = Branches::read(project).map(|branches| branches.default);
    let mut branches = branches.unwrap_or_default().into_iter();
    let Some((list, _)) = work.travels(project).filter(|_| work.merged.is_none()) else {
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
    let open = |url: String| ship::state(project, &url).as_deref() == Some("OPEN");
    if pulls::old(row).is_some_and(open) {
        let pull = row.tag("PR").unwrap_or_default();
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
            (Stage::Failed | Stage::Shipped | Stage::Asked, _) => (),
            (Stage::Passed, _) => {
                return Err(refuse(format!(
                    "the change for {id} has passed the check and is not published yet. Its next step: {} fix ship {}",
                    me(),
                    work.short()
                )))
            }
            _ if work.auto && !work.stale() => {
                return Err(refuse(format!(
                    "{id} is being fixed in the background right now, so there is nothing to do. Only if the user wants to give it up: {} fix stop {}",
                    me(),
                    work.short()
                )))
            }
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
            "there is already a branch for {id}: {}. Somebody may be working on it. Ask the user whether to go on there or to delete it",
            name.trim_start_matches("refs/heads/")
                .trim_start_matches("refs/remotes/")
        ))),
        None => Ok(()),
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
            let line = format!(
                "{} {}",
                step.work.all(),
                state(&step.work, &Pulls::load(project))
            );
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
    let lines = lines.collect::<Vec<_>>().join("\n");
    let answer = work.hear(&lines);
    if answer.words.is_empty() {
        let words = match work.stage {
            Stage::Checking => "pass, fix, ask",
            _ => "gone, ask, blocked, pass, fix",
        };
        return Err(refuse(format!("use one of: {words}")));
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
        self.also_seen(&answer);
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
        work::stays_inside(&folder)?;
        let path = folder.to_string_lossy();
        if folder.exists() {
            git(root, &["worktree", "remove", "--force", "--force", &path])?;
        }
        let args = ["worktree", "add", "--quiet", "--detach", &path, head];
        git_far(root, &args, Duration::from_secs(300))?;
        self.work.stage = Stage::Checking;
        self.work.checker = None;
        self.work.next_helper(None);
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
            // It could not check, and nobody else can say how that would have ended.
            let blocked = !Answer::blocked(&known.text, &self.work.ids)
                .words
                .is_empty();
            if blocked || (!known.words.is_empty() && word(known) != word(said)) {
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
        let judged = |id: &&String| answer.word(id).is_some_and(Word::judges);
        if let Some(id) = self.work.ids.iter().find(|id| !judged(id)) {
            return Err(refuse(format!(
                "there is no verdict for {} yet. If the check agent gave one, pass it on: {} fix next {} pass|fix|ask 'what it said'. Otherwise start it again.\n\n{}",
                &id[..4],
                me(),
                self.work.short(),
                brief::checker(&self.work, &self.settings, changed)
            )));
        }
        self.also_seen(&answer);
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
            self.work.next_helper(None);
            self.work.save(self.project)?;
            self.lines.push("The check agent objected.".into());
            self.lines.push(brief::fixer(&self.work, &self.settings));
            return Ok(());
        }
        let here = self.here()?;
        let begun = self.work.clone();
        for (id, mut question) in choice.into_iter().chain(with(&claims, Word::Ask)) {
            if question.is_empty() {
                question = "an agent says that a person has to decide this, but not what".into();
            }
            self.lines.push(commands::ask_in(&here, &id, &question)?);
            self.lines.push(format!("The question: {question}"));
            self.work.drop(&id);
        }
        if changed && self.work.ids.is_empty() {
            // Often the answer is that the change is right as it is.
            self.end(true)?;
            self.work = begun;
            self.work.tried = Some((head, answer.text));
            self.work.stage = Stage::Asked;
            self.lines.push(format!(
                "Nothing is published, and the change is kept. When the user has answered, go on from it: {}",
                self.work.again()
            ));
            return self.work.save(self.project);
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

    fn also_seen(&mut self, answer: &Answer) {
        if let Some(seen) = answer.also_seen() {
            turn::notice(self.project, &[seen.to_owned()]);
            self.lines.push(format!(
                "The agent also noticed this. Record what is real and new with `{} log --wait`, which leaves it to the user:\n{seen}",
                me()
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
        "The check agent passed the change for {}. The last step opens the pull request, or asks the user where there can be none. Don't bring the change into their files or publish it in another way. Run: {} fix ship {}",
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

/// One line for each fix on its way, and for what Auto-fix takes next.
fn status() -> io::Result<String> {
    let project = work::here()?;
    let all = work::all(&project);
    let data = store::read(&project.list)?;
    let list = List::read(&data);
    let next = turn::line(&project, &list, &all);
    if all.is_empty() && next.is_empty() {
        return Ok("No fix is on its way.".into());
    }
    let pulls = Pulls::load(&project);
    let lines = all.iter().flat_map(|work| {
        let rows = work.lines.iter().filter_map(|line| Row::parse(line));
        rows.map(|row| format!("{}  {} {}", &row.id[..4], state(work, &pulls), title(&row)))
    });
    let next = next.iter().map(|row| {
        let state = match answers::unknown(&project, row) {
            true => "waits, because the user gave its answer somewhere else or not at all",
            false => "waits in line",
        };
        format!("{}  [{state}] {}", list.short(row), title(row))
    });
    Ok(lines.chain(next).collect::<Vec<_>>().join("\n"))
}

pub fn state(work: &Work, pulls: &Pulls) -> String {
    match (work.stage, &work.url) {
        (Stage::Fixing, _) => "[being fixed]".into(),
        (Stage::Checking, _) => "[being checked]".into(),
        (Stage::Passed, _) => "[checked, not published]".into(),
        (Stage::Shipped, Some(url)) if pulls.now(url) == Now::Closed => {
            format!("[turned down in {url}]")
        }
        (Stage::Shipped, Some(url)) => format!("[solved in {url}]"),
        (Stage::Shipped, None) => "[solved]".into(),
        (Stage::Failed, _) => "[tried without success]".into(),
        (Stage::Asked, _) => "[begun, goes on after the user's answer]".into(),
    }
}

/// Whether the list has changes that no commit has yet. A private one is in no
/// commit at all.
fn changed(project: &Project) -> bool {
    let Some(list) = project.list_in_git() else {
        return true;
    };
    let args = ["status", "--porcelain", "--", &list];
    git(&project.root, &args).is_ok_and(|said| !said.is_empty())
}

/// Entries that didn't travel with their pull request close when it has arrived.
/// A list in the project belongs to its branch, so the fix has to be there too,
/// and an open pull request can be checked out just to look at it. Only looking
/// must not change a committed list, because that stops the next pull.
pub fn close_arrived(project: &Project, writes: bool) {
    // The look at the start of a session never waits for a server.
    let mut asks = writes;
    for mut work in work::all(project) {
        let ours = work.list == project.list_in_git();
        let open = work.stage == Stage::Shipped && ours && work.travels(project).is_none();
        let there = |work: &Work| {
            let here = || work.list.is_none() || work.is_in(project, "HEAD");
            arrived(project, work) && here()
        };
        if !open || !(writes || changed(project)) {
            continue;
        }
        if asks && !arrived(project, &work) {
            asks = ask_github(project, &mut work);
        }
        if !there(&work) {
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
    let _ = close_old(project, writes);
}

/// A commit says that it is the merge of this pull request, but others changed the
/// same lines, or the message is wrong. GitHub knows. Ask once for each commit.
/// Without an answer it is asked again, but not right now.
fn ask_github(project: &Project, work: &mut Work) -> bool {
    let new = work.claims(project);
    let Some(url) = work.url.clone().filter(|_| !new.is_empty()) else {
        return true;
    };
    match ship::state(project, &url).as_deref() {
        Some("MERGED") => work.merged = ship::merged(project, &url),
        Some("OPEN" | "CLOSED") => return work.denied(project, &new).is_ok(),
        _ => (),
    }
    let commit = work.merged.as_ref();
    commit.is_some_and(|commit| work.arrived_as(project, commit).is_ok())
}

/// The same for a pull request that version 3 had noted.
fn close_old(project: &Project, writes: bool) -> io::Result<()> {
    let pulls = Pulls::load(project);
    let data = store::read(&project.list)?;
    let list = List::read(&data);
    let here = |commit: &str| {
        let args = ["merge-base", "--is-ancestor", commit, "HEAD"];
        project.list_in_git().is_none() || git(&project.root, &args).is_ok()
    };
    let ends = list.rows.iter().filter(|row| row.ends_with_merge());
    let merged: Vec<_> = ends
        .filter_map(|row| Some((&*row.id, pulls.arrived(row)?)))
        .collect();
    if merged.is_empty() || !(writes || changed(project)) {
        return Ok(());
    }
    let solved = merged.iter().filter(|(_, commit)| here(commit));
    let ids: Vec<_> = solved.map(|(id, _)| *id).collect();
    if ids.is_empty() {
        return Ok(());
    }
    commands::close_in(project, &ids, None, false).map(drop)
}

/// What is known about the issues of this list. Work whose issues are all
/// closed is finished, unless they are closed only in the branch of the fix.
pub fn states(project: &Project, list: &List) -> BTreeMap<String, String> {
    let mut states = BTreeMap::new();
    let pulls = Pulls::load(project);
    for work in work::all(project) {
        let closed = |id: &String| {
            let mut rows = list.rows.iter();
            rows.any(|row| row.id == *id && row.entry.status == Status::Fixed)
        };
        let over = || work.stage != Stage::Shipped || work.old() || arrived(project, &work);
        if !work.running() && work.ids.iter().all(closed) && over() {
            let _ = work.delete(project);
            continue;
        }
        let state = state(&work, &pulls);
        for id in &work.ids {
            states.insert(id.clone(), state.clone());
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
            let answer = work.hear(text);
            let fits = |id: &String| match (work.stage, answer.word(id)) {
                (Stage::Checking, Some(word)) => word.judges(),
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
    // Without a name it could be any agent that writes these words. It takes
    // back nothing that our own agent said.
    let named = !kind.is_empty();
    if !named && work.said().is_some_and(|known| known.witnessed) {
        return Ok(None);
    }
    heard(&project, &mut work, text, named)
}

/// Antigravity: a new conversation has got an order. If it is ours, remember who
/// works on it.
pub fn ordered(prompt: &str, id: &str, starter: &str, cwd: &Path) -> io::Result<()> {
    let project = Project::find(cwd)?;
    let mut open = work::all(&project);
    open.retain(|work| matches!(work.stage, Stage::Fixing | Stage::Checking));
    for mut work in open {
        let change = work.head(&project);
        let change = change.and_then(|head| work.change(&project, &head));
        // One whose branch is gone doesn't stop the others.
        if change.is_ok_and(|it| brief::is_order(&work, prompt, !it.is_empty())) {
            work.next_helper(Some(Helper {
                id: id.to_owned(),
                starter: starter.to_owned(),
                asked: false,
                told: false,
            }));
            work.save(&project)?;
        }
    }
    Ok(())
}

/// Antigravity: the session writes to this conversation. If it is one of our
/// agents, it now knows more than our order.
pub fn written_to(id: &str, from: &str, root: &str, cwd: &Path) -> io::Result<()> {
    let project = Project::find(cwd)?;
    for mut work in work::all(&project) {
        let ours = |it: &&mut Helper| it.id == id && [root, &it.starter].contains(&from);
        if let Some(helper) = work.helper.as_mut().filter(ours) {
            helper.told = true;
            work.save(&project)?;
        }
    }
    Ok(())
}

/// Whether this conversation is one of our agents.
pub fn is_helper(conversation: &str, cwd: &Path) -> bool {
    let ours = |work: &Work| work.helper.as_ref().is_some_and(|it| it.id == conversation);
    Project::find(cwd).is_ok_and(|project| work::all(&project).iter().any(ours))
}

/// Antigravity: an agent sends a message. If it is a report, asking for more once
/// is help, asking for ever is not.
pub fn sent(
    text: &str,
    from: &str,
    to: &str,
    root: &str,
    cwd: &Path,
) -> io::Result<Option<String>> {
    let project = Project::find(cwd)?;
    let mut open = work::all(&project).into_iter();
    let ours = |work: &Work| work.helpers().any(|it| it.id == from);
    let Some(mut work) = open.find(ours) else {
        // An order that somebody has changed. It counts as on a host without names.
        return match to == root && from != root {
            true => ended("", text, cwd).map(|_| None),
            false => Ok(None),
        };
    };
    let to_starter = |it: &&Helper| it.id == from && it.starter == to;
    let at_work = matches!(work.stage, Stage::Fixing | Stage::Checking);
    let Some(helper) = work.helper.clone().filter(|it| at_work && to_starter(&it)) else {
        if work.helpers().any(|it| to_starter(&it)) {
            late(&project, &mut work, text)?;
        }
        return Ok(None);
    };
    let answer = work.hear(text);
    let blocked = !Answer::blocked(text, &work.ids).words.is_empty();
    let ours = |known: &Answer| known.witnessed || helper.told;
    let reported = |known: &Answer| ours(known) && !known.words.is_empty();
    if work.said().is_some_and(reported) && answer.words.is_empty() && !blocked {
        // A word after the report takes nothing back.
        aside(&project, &mut work, &answer);
        work.save(&project)?;
        return Ok(None);
    }
    let more = heard(&project, &mut work, text, !helper.told)?.filter(|_| !helper.asked);
    if more.is_some() {
        let asked = true;
        work.helper = Some(Helper { asked, ..helper });
        work.save(&project)?;
    }
    Ok(more)
}

/// One of our agents says more after its step is over. The next step has begun, so
/// this changes no verdict. But an objection has to reach a person.
fn late(project: &Project, work: &mut Work, text: &str) -> io::Result<()> {
    let answer = Answer::read(text, &work.ids);
    aside(project, work, &answer);
    let mut objects = answer
        .words
        .values()
        .filter(|(word, _)| matches!(word, Word::Fix | Word::Ask | Word::Blocked));
    if let Some((_, why)) = objects.next() {
        let why = format!("an agent said this after its report: {why}");
        work.person.get_or_insert(why);
    }
    work.save(project)
}

/// What an agent says besides its answer.
fn aside(project: &Project, work: &mut Work, answer: &Answer) {
    work.note(answer);
    // The session can read the report and record this before it asks what is next.
    if let Some(seen) = answer.also_seen() {
        turn::notice(project, &[seen.to_owned()]);
    }
}

/// Save what an agent said, and answer what is missing in it.
fn heard(
    project: &Project,
    work: &mut Work,
    text: &str,
    witnessed: bool,
) -> io::Result<Option<String>> {
    let copy = match work.stage {
        Stage::Checking => work.second(),
        _ => work.folder.clone(),
    };
    if !Work::has(&copy) {
        return Ok(None);
    }
    let mut answer = work.hear(text);
    answer.witnessed = witnessed;
    aside(project, work, &answer);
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
        answer.change = Some(work.change(project, &seen)?);
        work.checker = Some(answer);
    } else {
        let left = dirty(&copy, true)?;
        if !left.is_empty() {
            more = Some(format!(
                "Your copy still has changes without a commit:\n{left}\nCommit what belongs to the fix, undo or delete the rest, and repeat your report."
            ));
        } else if !missing.is_empty() && work.head(project)? == work.base {
            more = Some(format!(
                "There is no commit and no answer for: {}. Commit your change, or begin your last message with GONE, ASK or BLOCKED, then the ID and the reason.",
                missing.join(", ")
            ));
        }
        work.fixer = Some(answer);
    }
    work.save(project)?;
    Ok(more)
}
