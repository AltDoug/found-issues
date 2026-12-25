//! One fix on its way: which issues, which branch, which copy, how far.
//! Kept in the shared Git folder, so every session of this clone sees it.
use crate::answers;
use crate::folders;
use crate::git::{git, git_exact};
use crate::kept::Branches;
use crate::list::Row;
use crate::name::me;
use crate::observe::secret;
use crate::project::{real, slashes, Project};
use crate::store;
use crate::turn;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const EXPIRES: u64 = 3 * 60 * 60;
const PAUSE: u64 = 30 * 60;
const FORGOTTEN: u64 = 30 * 24 * 60 * 60;
/// Part of the name of every copy, to recognize them.
pub const COPIES: &str = ".claude/worktrees/found-issues-";

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Fixing,
    Checking,
    Passed,
    Shipped,
    Failed,
    /// There is a change, but the user has to answer something first.
    Asked,
}

/// How an agent's answer about one issue begins.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Word {
    Done,
    Gone,
    Pass,
    Ask,
    Fix,
    Blocked,
}

impl Word {
    /// Agents write it in capitals. "Fix the parser" is a sentence.
    fn capital(word: &str) -> Option<Self> {
        Some(match word {
            "DONE" => Self::Done,
            "GONE" => Self::Gone,
            "PASS" => Self::Pass,
            "ASK" => Self::Ask,
            "FIX" => Self::Fix,
            "BLOCKED" => Self::Blocked,
            _ => return None,
        })
    }

    /// What the check agent can say about a change.
    pub fn judges(self) -> bool {
        matches!(self, Self::Pass | Self::Fix | Self::Ask)
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Answer {
    /// The word for each issue, and the rest of its line.
    pub words: BTreeMap<String, (Word, String)>,
    pub text: String,
    /// The change that the check agent saw. See `Work::change`.
    #[serde(default)]
    pub change: Option<String>,
    /// The host told us that this agent ended. Otherwise the session said so.
    #[serde(default)]
    pub witnessed: bool,
}

/// Git shows a changed file as `:100644 100644 OLD NEW M<tab>file`.
fn version(line: &str) -> Option<(&str, &str)> {
    let (about, file) = line.split_once('\t')?;
    Some((file, about.split(' ').nth(3)?))
}

/// A line like `PASS k3fw` or `**ASK k3fw:** Which price?` in its parts.
fn verdict<'i, 't>(line: &'t str, ids: &'i [String]) -> Option<(Word, &'i String, &'t str)> {
    let line = line.trim_start_matches(|c: char| !c.is_ascii_alphabetic());
    let end = line.find(|c: char| !c.is_ascii_uppercase());
    let (first, rest) = line.split_at(end.unwrap_or(line.len()));
    let word = Word::capital(first)?;
    let named = |part: &str| {
        let mut ids = ids.iter().filter(|_| part.len() >= 4);
        ids.find(|id| id.starts_with(part))
    };
    let id = match ids {
        [only] => only,
        // The first one that the line names. A path behind it can hold another.
        _ => rest
            .split(|c: char| !c.is_ascii_alphanumeric())
            .find_map(named)?,
    };
    // The ID can be written in full or shortened.
    let first = |at: &usize| !rest[..*at].contains(char::is_alphanumeric);
    let start = rest.find(&id[..4]).filter(first).unwrap_or(0);
    let same = rest[start..].bytes().zip(id.bytes());
    let start = start + same.take_while(|(a, b)| a == b).count();
    // What closes the word, as in `DONE k3fw:` or **DONE k3fw:**
    let more = &rest[start..];
    let (glued, after) = more.split_at(more.find(char::is_whitespace).unwrap_or(more.len()));
    let more = match glued.contains(char::is_alphanumeric) {
        true => more,
        false => after,
    };
    let more = more.trim_start_matches([' ', ':', '*', '-', '–', '—']);
    Some((word, id, more.trim()))
}

fn first(text: &str) -> Option<&str> {
    let mut lines = text.lines();
    lines.find(|line| line.contains(char::is_alphanumeric))
}

/// `PASS k3fw` or `PASS for k3fw`.
fn names(line: &str, ids: &[String]) -> bool {
    let line = line.trim_start_matches(|c: char| !c.is_ascii_alphabetic());
    let words = line.split(|c: char| !c.is_ascii_alphanumeric());
    let mut near = words.filter(|word| !word.is_empty()).skip(1).take(2);
    near.any(|word| {
        let word = word.to_ascii_lowercase();
        word.len() >= 4 && ids.iter().any(|id| id.starts_with(&word))
    })
}

/// `**PASS**` or `PASS: it works`, but not `PASS src/a.test.ts`.
fn stands_alone(line: &str) -> bool {
    let line = line.trim_start_matches(|c: char| !c.is_ascii_alphabetic());
    let rest = line.trim_start_matches(|c: char| c.is_ascii_uppercase());
    let rest = rest.trim_start_matches(['*', '`', '_', ' ']);
    rest.is_empty() || rest.starts_with([':', '.', ',', '-', '–', '—'])
}

/// Where a line begins with this heading. The same words can also stand in the
/// middle of a sentence.
fn heading(text: &str, name: &str) -> Option<usize> {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let words = line.trim_start_matches(|c: char| !c.is_alphanumeric());
        if words.starts_with(name) {
            return Some(at);
        }
        at += line.len();
    }
    None
}

/// What an agent has to say besides its answer.
const HEADINGS: [&str; 2] = ["ALSO SEEN", "PERSON"];

impl Answer {
    /// If an issue has several verdicts, the one that asks for more work counts.
    pub fn read(text: &str, ids: &[String]) -> Self {
        Self::only(text, ids, |_, _| true)
    }

    /// The same for the check agent, which has three answers. A check that could
    /// not be done is no pass, and it takes no objection back.
    pub fn judge(text: &str, ids: &[String]) -> Self {
        let first = first(text);
        let mut judged = Self::only(text, ids, |word, line| match word {
            // The output of a test can begin like this as well.
            Word::Pass => names(line, ids) || (first == Some(line) && stands_alone(line)),
            word => word.judges(),
        });
        let blocked = Self::blocked(text, ids);
        judged
            .words
            .retain(|id, (word, _)| *word != Word::Pass || blocked.word(id).is_none());
        judged
    }

    /// Where this agent says that it could not do its work.
    pub fn blocked(text: &str, ids: &[String]) -> Self {
        let first = first(text);
        Self::only(text, ids, |word, line| {
            word == Word::Blocked && (names(line, ids) || first == Some(line))
        })
    }

    fn only(text: &str, ids: &[String], counts: impl Fn(Word, &str) -> bool) -> Self {
        let mut words: BTreeMap<String, (Word, String)> = BTreeMap::new();
        let lines: Vec<_> = text.lines().collect();
        for (at, line) in lines.iter().enumerate() {
            let Some((word, id, mut more)) = verdict(line, ids) else {
                continue;
            };
            if !counts(word, line) {
                continue;
            }
            if more.is_empty() {
                // It can stand below its heading.
                let written = |line: &&&str| line.contains(char::is_alphanumeric);
                let mut below = lines[at + 1..].iter().filter(written);
                let next = below.next().map_or("", |line| line.trim());
                let other = verdict(next, ids).is_some();
                let other = other || HEADINGS.iter().any(|name| heading(next, name).is_some());
                more = if other { "" } else { next };
            }
            match words.get(id) {
                Some((known, _)) if *known >= word => (),
                _ => {
                    words.insert(id.clone(), (word, more.to_owned()));
                }
            }
        }
        Self {
            words,
            text: text.trim().to_owned(),
            ..Self::default()
        }
    }

    pub fn word(&self, id: &str) -> Option<Word> {
        self.words.get(id).map(|(word, _)| *word)
    }

    /// The part after this heading, which can begin in the same line.
    fn section(&self, name: &str) -> Option<&str> {
        let text = &self.text[heading(&self.text, name)?..];
        let text = &text[text.find(name)? + name.len()..];
        // The other heading ends it.
        let end = HEADINGS.iter().filter(|other| **other != name);
        let end = end.filter_map(|other| heading(text, other)).min();
        let text = text[..end.unwrap_or(text.len())].trim_start_matches([':', '*', '`']);
        let text = text.trim();
        let word = text.trim_matches(|c: char| !c.is_alphanumeric());
        let nothing = ["", "none", "no", "nobody", "nothing", "n/a"];
        let known = !nothing.contains(&word.to_lowercase().as_str());
        known.then_some(text)
    }

    pub fn also_seen(&self) -> Option<&str> {
        self.section("ALSO SEEN")
    }

    /// Why a person has to look at the change before it is merged.
    pub fn person(&self) -> Option<&str> {
        self.section("PERSON")?.lines().next()
    }

    /// The report for people: no words for the program or the session.
    pub fn report(&self, ids: &[String]) -> String {
        let end = HEADINGS
            .iter()
            .filter_map(|name| heading(&self.text, name))
            .min();
        let text = &self.text[..end.unwrap_or(self.text.len())];
        let text = text.trim_end_matches(|c: char| c.is_whitespace() || "#*-`".contains(c));
        let lines = text.lines().map(|line| match verdict(line, ids) {
            Some((_, _, more)) if ids.len() > 1 && !more.is_empty() => format!("- {more}"),
            Some((_, _, more)) => more.to_owned(),
            None => line.to_owned(),
        });
        lines.collect::<Vec<_>>().join("\n").trim().to_owned()
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Work {
    /// The first issue it started with. Its copies and its file have this name.
    name: String,
    pub ids: Vec<String>,
    /// The entries as they were recorded.
    pub lines: Vec<String>,
    /// What the user has answered here, for each issue.
    #[serde(default)]
    pub answers: Option<BTreeMap<String, Vec<String>>>,
    pub branch: String,
    /// The commit it started from, and the branch it should go to.
    pub base: String,
    pub target: String,
    pub folder: PathBuf,
    /// Where the project is in there, if it is only a part of the repository.
    #[serde(default)]
    part: String,
    /// Where somebody asked for it, and the list there as Git names it.
    pub origin: PathBuf,
    pub list: Option<String>,
    pub stage: Stage,
    pub round: u8,
    pub auto: bool,
    seen: u64,
    /// What the fix agent said last, and what the check agent said.
    pub fixer: Option<Answer>,
    pub checker: Option<Answer>,
    /// Why somebody has to look before a merge, as soon as one agent says so.
    #[serde(default)]
    pub person: Option<String>,
    /// A try that did not pass: its last commit, and what the check agent said.
    #[serde(default)]
    pub tried: Option<(String, String)>,
    /// The commit that passed.
    pub passed: Option<String>,
    /// The commits that were made to go out. The server can have one of them.
    #[serde(default)]
    pub sent: Vec<String>,
    pub url: Option<String>,
    /// The commit that GitHub made of it, if somebody asked.
    #[serde(default)]
    pub merged: Option<String>,
    /// Commits that say so, and GitHub said no.
    #[serde(default)]
    denied: Vec<String>,
    /// Closing the entry in the pull request would collide with another one.
    #[serde(default)]
    pub stays: bool,
    /// Who works on this step, where the host has no names for agents.
    #[serde(default)]
    pub helper: Option<Helper>,
    /// Who worked on the steps before.
    #[serde(default)]
    pub earlier: Vec<Helper>,
}

/// The conversation of an agent that was started with exactly our order.
#[derive(Clone, Deserialize, Serialize)]
pub struct Helper {
    pub id: String,
    /// Who started it. Only a message to this one is a report.
    pub starter: String,
    /// It was asked to complete its report. Once is enough.
    pub asked: bool,
    /// Somebody wrote to it after the order. Then its verdict isn't only its own.
    pub told: bool,
}

pub fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs())
}

fn folder(shared: &Path) -> PathBuf {
    shared.join("found-issues/work")
}

impl Work {
    pub fn new(project: &Project, rows: &[&Row], from: (String, String), auto: bool) -> Self {
        let name = &rows[0].id[..4];
        let (target, base) = from;
        Self {
            name: name.to_owned(),
            ids: rows.iter().map(|row| row.id.clone()).collect(),
            lines: rows.iter().map(|row| row.entry.raw.to_owned()).collect(),
            answers: Some(
                rows.iter()
                    .map(|row| (row.id.clone(), answers::given(project, &row.id)))
                    .collect(),
            ),
            branch: format!(
                "fix/{}-{name}",
                slug(&folders::short(rows[0].text(), project))
            ),
            base,
            target,
            folder: project.root.join(format!("{COPIES}{name}")),
            part: project
                .base
                .strip_prefix(&project.root)
                .map(slashes)
                .unwrap_or_default(),
            origin: project.base.clone(),
            list: project.list_in_git(),
            stage: Stage::Fixing,
            round: 1,
            auto,
            seen: now(),
            fixer: None,
            checker: None,
            person: None,
            tried: None,
            passed: None,
            sent: Vec::new(),
            url: None,
            merged: None,
            denied: Vec::new(),
            stays: false,
            helper: None,
            earlier: Vec::new(),
        }
    }

    /// The branch of a rejected pull request can still be on the server.
    pub fn find_branch_name(&mut self, taken: &[String]) {
        let first = self.branch.clone();
        let mut times = 1;
        while taken
            .iter()
            .any(|name| name.ends_with(&format!("/{}", self.branch)))
        {
            times += 1;
            let start = first.strip_suffix(&self.name).unwrap_or(&first);
            self.branch = format!("{start}{times}-{}", self.name);
        }
    }

    /// What to type for this fix.
    pub fn short(&self) -> &str {
        &self.ids[0][..4]
    }

    /// All issues of this fix, for a sentence.
    pub fn all(&self) -> String {
        let short: Vec<_> = self.ids.iter().map(|id| &id[..4]).collect();
        short.join(", ")
    }

    /// The command for another try.
    pub fn again(&self) -> String {
        let auto = if self.auto { " --auto" } else { "" };
        format!("{} fix start {}{auto}", me(), self.all().replace(',', ""))
    }

    /// The copies are gone and the first issue may be free again.
    pub fn rename(&mut self) {
        self.name = self.short().to_owned();
    }

    /// Whether both are written down in the same file.
    pub fn replaces(&self, other: &Self) -> bool {
        self.name == other.name
    }

    /// Whether the copies of this fix have the name of that issue.
    pub fn is_named(&self, id: &str) -> bool {
        self.name == id
    }

    /// The stricter answer wins, also over a later round.
    pub fn note(&mut self, answer: &Answer) {
        let person = || answer.person().map(str::to_owned);
        self.person = self.person.take().or_else(person);
    }

    /// Who works on it now, and who did before.
    pub fn helpers(&self) -> impl Iterator<Item = &Helper> {
        self.helper.iter().chain(&self.earlier)
    }

    /// Another agent does what comes now.
    pub fn next_helper(&mut self, next: Option<Helper>) {
        self.earlier
            .extend(std::mem::replace(&mut self.helper, next));
    }

    /// Go on without this issue.
    pub fn drop(&mut self, id: &str) {
        if let Some(at) = self.ids.iter().position(|other| other == id) {
            self.ids.remove(at);
            self.lines.remove(at);
        }
        for answer in [&mut self.fixer, &mut self.checker].into_iter().flatten() {
            answer.words.remove(id);
        }
    }

    /// Where the agents work: the part of the copy that the entries talk about.
    pub fn inside(&self, copy: &Path) -> PathBuf {
        let part = copy.join(&self.part);
        if self.part.is_empty() || !part.is_dir() {
            return copy.to_owned();
        }
        part
    }

    /// The check agent's own copy.
    pub fn second(&self) -> PathBuf {
        let mut name = self.folder.as_os_str().to_owned();
        name.push("-check");
        name.into()
    }

    pub fn running(&self) -> bool {
        matches!(self.stage, Stage::Fixing | Stage::Checking | Stage::Passed)
    }

    /// Published, and nobody has heard of a merge yet.
    pub fn waits_for_merge(&self) -> bool {
        self.stage == Stage::Shipped && self.merged.is_none() && self.url.is_some()
    }

    /// Nobody went on with it for a long time.
    pub fn stale(&self) -> bool {
        self.running() && now().saturating_sub(self.seen) > EXPIRES
    }

    /// An automatic fix whose session ended just before the last step.
    pub fn left(&self) -> bool {
        self.auto && self.stage == Stage::Passed && now().saturating_sub(self.seen) > PAUSE
    }

    /// A pull request that nobody has merged for weeks.
    pub fn old(&self) -> bool {
        now().saturating_sub(self.seen) > FORGOTTEN
    }

    /// Nobody will miss it. A change that passed the check stays until the
    /// user decides.
    fn expired(&self) -> bool {
        let said = |id: &String| self.checker.as_ref()?.word(id);
        let passed = self.ids.iter().all(|id| said(id) == Some(Word::Pass));
        self.stale() && self.stage != Stage::Passed && !passed
    }

    /// Reserve the issue. Only one session can. This takes the place of an
    /// earlier try that is over.
    pub fn claim(&self, project: &Project) -> io::Result<()> {
        let over = |old: Self| !old.running() && old.ids.iter().any(|id| self.ids.contains(id));
        store::update(&self.file(project)?, "", |old| {
            if !old.trim().is_empty() && !serde_json::from_str(old).is_ok_and(over) {
                return Err(io::Error::other(
                    "another session has just started this fix",
                ));
            }
            Ok((serde_json::to_string_pretty(self)? + "\n", ()))
        })
    }

    fn file(&self, project: &Project) -> io::Result<PathBuf> {
        Ok(folder(shared(project)?).join(format!("{}.json", self.name)))
    }

    /// Write it down. This also extends the reservation.
    pub fn save(&mut self, project: &Project) -> io::Result<()> {
        self.seen = now();
        let text = serde_json::to_string_pretty(self)? + "\n";
        store::update(&self.file(project)?, "", |_| Ok((text, ())))
    }

    /// Remember the merge, unless a command has begun it anew or ended it since.
    pub fn arrived_as(&self, project: &Project, commit: &str) -> io::Result<()> {
        self.learn(project, |latest| latest.merged = Some(commit.to_owned()))
    }

    /// Remember that these commits are not the merge.
    pub fn denied(&self, project: &Project, commits: &[String]) -> io::Result<()> {
        self.learn(project, |latest| latest.denied.extend_from_slice(commits))
    }

    fn learn(&self, project: &Project, edit: impl FnOnce(&mut Self)) -> io::Result<()> {
        store::update(&self.file(project)?, "", |text| {
            let mut latest: Self = serde_json::from_str(text)?;
            if latest.waits_for_merge() && latest.url == self.url {
                edit(&mut latest);
            }
            Ok((serde_json::to_string_pretty(&latest)? + "\n", ()))
        })
    }

    /// Changed files with their old and new contents, as Git names them.
    /// The list is left out: closing the entry is not part of the fix.
    pub fn change(&self, project: &Project, commit: &str) -> io::Result<String> {
        let args = [
            "diff-tree",
            "-r",
            "--no-renames",
            "--abbrev=40",
            &self.base,
            commit,
        ];
        let all = git(&project.root, &args)?;
        let other = |line: &&str| line.split('\t').nth(1) != self.list.as_deref();
        Ok(all.lines().filter(other).collect::<Vec<_>>().join("\n"))
    }

    /// What the agent of this step has said so far.
    pub fn said(&self) -> Option<&Answer> {
        match self.stage {
            Stage::Checking => self.checker.as_ref(),
            _ => self.fixer.as_ref(),
        }
    }

    /// What the agent that is at work says about each issue.
    pub fn hear(&self, text: &str) -> Answer {
        match self.stage {
            Stage::Checking => Answer::judge(text, &self.ids),
            _ => Answer::read(text, &self.ids),
        }
    }

    /// The files of the checked change and their new versions.
    fn versions(&self) -> Vec<(&str, &str)> {
        let change = self.checker.as_ref().and_then(|it| it.change.as_deref());
        change
            .unwrap_or_default()
            .lines()
            .filter_map(version)
            .collect()
    }

    /// The commits that say that they are the merge of this pull request.
    fn named_in(&self, project: &Project, range: &str) -> Vec<String> {
        let number = self
            .url
            .as_deref()
            .and_then(|url| url.rsplit_once("/pull/"));
        let Some((_, number)) = number else {
            return Vec::new();
        };
        let one = format!("(#{number})");
        let other = format!("Merge pull request #{number} from ");
        let args = ["log", "--format=%H %s", range];
        let log = git(&project.root, &args).unwrap_or_default();
        let lines = log.lines().filter_map(|line| line.split_once(' '));
        lines
            .filter(|(_, text)| text.ends_with(&one) || text.starts_with(&other))
            .map(|(commit, _)| commit.to_owned())
            .collect()
    }

    /// The lines that change between two commits and those around them, wherever
    /// they are now.
    fn lines(&self, project: &Project, from: &str, to: &str) -> Option<Vec<String>> {
        let args = [
            &["diff-tree", "-r", "-p", "-U3", "--binary", "--no-renames"][..],
            // The project can name programs for this.
            &["--no-ext-diff", "--no-textconv", from, to],
        ];
        let diff = git_exact(&project.root, &args.concat()).ok()?;
        let mut lines = Vec::new();
        let mut list = false;
        for line in diff.lines() {
            if let Some(files) = line.strip_prefix("diff --git ") {
                let own = |name: &String| files == format!("a/{name} b/{name}");
                list = self.list.as_ref().is_some_and(own);
            }
            if !list && !line.starts_with("@@ ") && !line.starts_with("index ") {
                lines.push(line.to_owned());
            }
        }
        Some(lines)
    }

    /// Whether GitHub merged it into this branch, as its usual messages say. Such
    /// a message can be on any commit, so it has to bring the same lines.
    fn is_named_in(&self, project: &Project, range: &str) -> bool {
        let named = self.named_in(project, range);
        let passed = self.passed.as_deref().filter(|_| !named.is_empty());
        let ours = passed.and_then(|commit| self.lines(project, &self.base, commit));
        let ours = ours.filter(|lines| !lines.is_empty());
        let same = |commit: &String| self.lines(project, &format!("{commit}^1"), commit) == ours;
        ours.is_some() && named.iter().any(same)
    }

    /// Commits of the default branch that say that they are the merge, without
    /// those that GitHub knows nothing of.
    pub fn claims(&self, project: &Project) -> Vec<String> {
        let branches = Branches::read(project).map(|branches| branches.default);
        let branches = branches.unwrap_or_default().into_iter();
        let mut all: Vec<_> = branches
            .flat_map(|branch| self.named_in(project, &format!("{}..{branch}", self.base)))
            .filter(|commit| !self.denied.contains(commit))
            .collect();
        all.sort();
        all.dedup();
        all
    }

    /// Whether this branch had exactly these versions of the changed files,
    /// also if they came as one commit. If others changed these files as well,
    /// only the message can tell which commit to look at.
    pub fn is_in(&self, project: &Project, branch: &str) -> bool {
        let range = format!("{}..{branch}", self.base);
        let known = |commit: &String| {
            let args = ["merge-base", "--is-ancestor", commit, branch];
            git(&project.root, &args).is_ok()
        };
        if self.merged.as_ref().is_some_and(known) || self.is_named_in(project, &range) {
            return true;
        }
        let args = [
            "log",
            "--raw",
            "-m",
            "--no-renames",
            "--abbrev=40",
            "--format=",
            &range,
        ];
        let log = git(&project.root, &args).unwrap_or_default();
        let there: Vec<_> = log.lines().filter_map(version).collect();
        let ours = self.versions();
        !ours.is_empty() && ours.iter().all(|one| there.contains(one))
    }

    /// Whether it changes this file, as Git names it.
    pub fn changes(&self, file: &str) -> bool {
        self.versions().iter().any(|(name, _)| *name == file)
    }

    /// The last commit of the fix.
    pub fn head(&self, project: &Project) -> io::Result<String> {
        let name = format!("refs/heads/{}", self.branch);
        git(&project.root, &["rev-parse", "--verify", "--quiet", &name])
    }

    /// The list that closes the entry in the pull request, as it was at the
    /// start. A private list stays here. A list that the default branch doesn't
    /// have yet would meet its other version later.
    pub fn travels(&self, project: &Project) -> Option<(&str, String)> {
        if self.stays {
            return None;
        }
        let list = self.list.as_deref()?;
        let name = format!("{}:{list}", self.base);
        let data = git_exact(&project.root, &["show", &name]).ok()?;
        Some((list, data))
    }

    /// The commits of the agent that were checked, for `git log`. Among them can
    /// be newer ones of others.
    pub fn own(&self, project: &Project) -> Vec<String> {
        let server = format!("refs/remotes/origin/{}", self.target);
        let last = self.passed.as_ref().unwrap_or(&self.branch);
        let mut range = vec![last.clone(), format!("^{}", self.base)];
        if git(
            &project.root,
            &["rev-parse", "--verify", "--quiet", &server],
        )
        .is_ok()
        {
            range.push(format!("^{server}"));
        }
        range
    }

    /// Whether the agents still have this copy. Without this file Git would
    /// take the user's own project for it.
    pub fn has(copy: &Path) -> bool {
        copy.join(".git").is_file()
    }

    pub fn scratch(&self, project: &Project) -> io::Result<PathBuf> {
        Ok(self.file(project)?.with_extension("index"))
    }

    /// Remove the copies. The branch goes too, unless it was published.
    pub fn clean(&self, project: &Project, branch: bool) {
        // We may be inside of a copy.
        let Ok(place) = shared(project) else {
            return;
        };
        for folder in [self.second(), self.folder.clone()] {
            if folder.exists() {
                let path = folder.to_string_lossy();
                let _ = git(place, &["worktree", "remove", "--force", &path]);
            }
        }
        let _ = git(place, &["worktree", "prune"]);
        if branch {
            let _ = git(place, &["branch", "-D", &self.branch]);
        }
    }

    pub fn delete(&self, project: &Project) -> io::Result<()> {
        fs::remove_file(self.file(project)?)
    }
}

/// A few words of the issue for the name of the branch.
fn slug(text: &str) -> String {
    // An entry that somebody wrote by hand can hold one.
    let text = if secret(text) { "" } else { text };
    let words = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty());
    let mut slug = String::new();
    for word in words.take(6) {
        if slug.len() + word.len() > 40 {
            break;
        }
        if !slug.is_empty() {
            slug.push('-');
        }
        slug += &word.to_ascii_lowercase();
    }
    if slug.is_empty() {
        slug.push_str("issue");
    }
    slug
}

pub fn shared(project: &Project) -> io::Result<&Path> {
    project.shared.as_deref().ok_or_else(|| {
        io::Error::other("this folder is not in Git, so there is no branch to work on. Use the two agents directly")
    })
}

/// Everything on its way in this clone, also what expired.
pub fn stored(project: &Project) -> Vec<Work> {
    let Some(shared) = &project.shared else {
        return Vec::new();
    };
    let files = fs::read_dir(folder(shared)).into_iter().flatten().flatten();
    files
        .filter(|file| file.path().extension().is_some_and(|e| e == "json"))
        .filter_map(|file| serde_json::from_str(&store::read(&file.path()).ok()?).ok())
        .collect()
}

/// Everything on its way in this clone. What expired is cleaned up.
pub fn all(project: &Project) -> Vec<Work> {
    let mut all = stored(project);
    all.retain(|work| {
        if work.expired() {
            work.clean(project, true);
            if work.delete(project).is_ok() && work.auto {
                turn::again(project, &work.ids);
            }
        }
        !work.expired()
    });
    all.sort_by(|a, b| a.ids.cmp(&b.ids));
    all
}

pub fn find(project: &Project, word: &str) -> io::Result<Work> {
    let word = word.trim_start_matches('#');
    let fits = |work: &Work| word.len() > 2 && work.ids.iter().any(|id| id.starts_with(word));
    all(project).into_iter().find(fits).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("no fix for {word} is running"),
        )
    })
}

/// The project that a command is about. The shell of a session can still be in
/// a copy, which goes away. The list is the one where the fix was asked for.
pub fn here() -> io::Result<Project> {
    let project = Project::find(Path::new("."))?;
    if !is_copy(&project.root) {
        return Ok(project);
    }
    let folder = |work: &Work| [work.folder.clone(), work.second()].contains(&project.root);
    let work = stored(&project).into_iter().find(folder);
    work.map_or(Ok(project), |work| Project::find(&work.origin))
}

/// A project can bring a link in the place of this copy or of a folder above it.
/// The copy would end up wherever that leads. A link that Git doesn't know was
/// made by the user, who may want it so.
pub fn stays_inside(copy: &Path) -> io::Result<()> {
    let depth = Path::new(COPIES).components().count();
    let Some(root) = copy.ancestors().nth(depth) else {
        return Ok(());
    };
    let mut there = copy.ancestors();
    let there = there.find(|path| path.symlink_metadata().is_ok());
    if there.is_none_or(|path| real(path).is_ok_and(|path| path.starts_with(root))) {
        return Ok(());
    }
    // The first link on the way counts. Everything behind it is where it leads.
    let way: Vec<_> = copy.ancestors().take(depth).collect();
    let link = way.into_iter().rev().find(|path| path.is_symlink());
    let Some((link, folder)) = link.and_then(|path| Some((path, path.parent()?))) else {
        return Ok(());
    };
    // Its folder can be a submodule, which has files of its own.
    let known = git(folder, &["ls-files", "--stage", "-z"])?;
    let leads = link.read_link().ok();
    let is_it = |line: &str| {
        let path = line.split_once('\t').map_or("", |(_, path)| path);
        // Many a computer finds the same file under several names.
        let ours = line.starts_with("120000 ") && !path.contains('/');
        ours && folder.join(path).read_link().ok() == leads
    };
    if !known.split('\0').any(is_it) {
        return Ok(());
    }
    let name = link.strip_prefix(root).map(slashes).unwrap_or_default();
    Err(io::Error::other(format!(
        "{name} is a link that belongs to this project and leads out of it. The copy for the fix would end up there. Ask the user about it"
    )))
}

/// Whether this folder is one of the copies.
pub fn is_copy(path: &Path) -> bool {
    crate::project::slashes(path).contains(COPIES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_read_line_by_line() {
        let ids = ["k3fw2222".to_owned(), "m2xd3333".to_owned()];
        let text = "Both looked at.\n\n**PASS k3fw** ran it twice\nFix the other one first.\n\n### FIX `m2xd`: still 3 instead of 4\nPASS for the tests\n- ASK k3fw2222 - Which price?";
        let answer = Answer::read(text, &ids);
        assert_eq!(answer.words["k3fw2222"], (Word::Ask, "Which price?".into()));
        assert_eq!(
            answer.words["m2xd3333"],
            (Word::Fix, "still 3 instead of 4".into())
        );
        for text in [
            "`DONE k3fw:` `a` prints 0",
            "DONE k3fw `a` prints 0",
            "**DONE** (k3fw): `a` prints 0",
        ] {
            assert_eq!(
                Answer::read(text, &ids[..1]).report(&ids[..1]),
                "`a` prints 0"
            );
        }
        let code = Answer::read("**GONE k3fw:** `a 0` prints 0", &ids);
        assert_eq!(
            code.words["k3fw2222"],
            (Word::Gone, "`a 0` prints 0".into())
        );
        // A copy has the name of the first issue.
        let path = Answer::read("GONE m2xd: /found-issues-k3fw/a.py is fine", &ids);
        let fine = "/found-issues-k3fw/a.py is fine".to_owned();
        assert_eq!(path.words["m2xd3333"], (Word::Gone, fine));
        assert_eq!(path.words.len(), 1);
        let path = Answer::read("GONE: see /found-issues-k3fw/a.py", &ids[..1]);
        assert_eq!(path.report(&ids[..1]), "see /found-issues-k3fw/a.py");
        let alone = Answer::read("PASS\n\nAll good.", &ids[..1]);
        assert_eq!(alone.word(&ids[0]), Some(Word::Pass));
        assert!(Answer::read("I would pass this. PASSED", &ids)
            .words
            .is_empty());
    }

    #[test]
    fn a_heading_counts_only_at_the_start_of_a_line() {
        let ids = ["k3fw2222".to_owned()];
        let read = |text| Answer::read(text, &ids);
        let text = "PASS k3fw: fine, except for what is under `ALSO SEEN`.\n\nRan 9 inputs.\n\n- `ALSO SEEN:` a.py:3 is odd\nPERSON: it is about logins\nsay two";
        let answer = read(text);
        assert_eq!(
            answer.report(&ids),
            "fine, except for what is under `ALSO SEEN`.\n\nRan 9 inputs."
        );
        assert_eq!(answer.also_seen(), Some("a.py:3 is odd"));
        assert_eq!(answer.person(), Some("it is about logins"));
        let answer = read("PASS k3fw: ok\n\n**PERSON:** none.\n**ALSO SEEN:** Nothing");
        assert_eq!((answer.person(), answer.also_seen()), (None, None));
    }

    #[test]
    fn a_branch_name_is_short_and_plain() {
        assert_eq!(
            slug("The total (of `x`) is WRONG, sometimes — by 1"),
            "the-total-of-x-is-wrong"
        );
        assert_eq!(slug("—"), "issue");
    }

    #[test]
    fn only_a_pass_is_a_pass() {
        let ids = ["k3fw".to_owned(), "m2xd".to_owned()];
        let word = |text| Answer::judge(text, &ids).word("k3fw");
        for text in [
            "BLOCKED k3fw: no database here",
            "DONE k3fw: it works",
            "GONE k3fw: already solved",
            "PASS k3fw: the unit tests\nBLOCKED k3fw: the rest needs a database",
            "FAIL k3fw: prints nothing\n\nPASS src/other.test.ts\nFAIL src/a.test.ts",
            "UNSURE\n- PASS/FAIL table: empty\n- PASS",
            "PASS src/other.test.ts\nFAIL src/a.test.ts",
        ] {
            let alone = Answer::judge(text, &ids[..1]);
            assert_eq!(alone.word("k3fw"), None, "{text}");
            assert_eq!(word(text), None, "{text}");
        }
        let only = "BLOCKED: no database\nPASS k3fw: the unit tests";
        assert_eq!(Answer::judge(only, &ids[..1]).word("k3fw"), None);
        assert_eq!(word("GONE k3fw is right.\nPASS k3fw: x"), Some(Word::Pass));
        for text in [
            "**PASS**\n\nAll good.",
            "**PASS:** ran 9 inputs",
            "1. PASS `k3fw`: x",
            "PASS for K3FW",
            // Not every line that begins like this is about the check.
            "PASS k3fw: all states are there\n\n```\nDONE  3\nBLOCKED  2\n```",
        ] {
            let alone = Answer::judge(text, &ids[..1]);
            assert_eq!(alone.word("k3fw"), Some(Word::Pass), "{text}");
        }
        let both = "BLOCKED k3fw: no database\nFIX k3fw: it prints nothing";
        assert_eq!(word(both), Some(Word::Fix));
        // One issue that was not checked is no reason to forget the other.
        let two = Answer::judge("BLOCKED k3fw: x\nPASS m2xd: y", &ids);
        assert_eq!(
            (two.word("k3fw"), two.word("m2xd")),
            (None, Some(Word::Pass))
        );
    }
}
