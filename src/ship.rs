//! Publish a checked change: close the entry in its branch, open the pull
//! request, and let GitHub merge it if everything the user asked for holds.
use crate::careful;
use crate::commands::{self, clean};
use crate::fix::refuse;
use crate::git::{self, git, git_far};
use crate::list::{List, Row};
use crate::name::me;
use crate::observe::secret;
use crate::project::{slashes, Project};
use crate::pulls::Pulls;
use crate::settings::Settings;
use crate::work::{self, Answer, Stage, Word, Work};
use serde_json::Value;
use std::env;
use std::io;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

/// Commits and pushes can start the project's own checks.
pub const PATIENCE: Duration = Duration::from_secs(15 * 60);
const LONGEST: usize = 3000;
/// Many users have a general rule that agents merge their own work.
const LEAVE: &str = "Don't merge it yourself, also if other rules allow that for your own work.";
/// What Git leaves in its folder while it waits for the user.
const BEGUN: [&str; 6] = [
    "MERGE_HEAD",
    "CHERRY_PICK_HEAD",
    "REVERT_HEAD",
    "sequencer",
    "rebase-merge",
    "rebase-apply",
];

pub fn ship(id: &str, apply: bool) -> io::Result<String> {
    let project = work::here()?;
    let mut work = work::find(&project, id)?;
    let next = format!("{} fix next {}", me(), work.short());
    match work.stage {
        Stage::Passed => (),
        Stage::Shipped | Stage::Failed => {
            return Ok(format!(
                "{} {}",
                work.all(),
                crate::fix::state(&work, &Pulls::load(&project))
            ))
        }
        _ => return Err(refuse(format!("this is not checked yet. Run: {next}"))),
    }
    let head = work.head(&project)?;
    checked(&project, &mut work, &head, &next)?;
    if apply {
        return merge_here(&project, &work);
    }
    let repo = match Repo::find(&project) {
        Ok(repo) => repo,
        Err(e) => return show(&project, &work, &e),
    };
    // Others may have merged something since the start.
    let args = ["fetch", "--quiet", "origin", &work.target];
    let _ = git_far(&project.root, &args, Duration::from_secs(30));
    close_in_branch(&project, &mut work)?;
    // An agent that still runs can have added something. Exactly this goes out.
    let head = clean_messages(&project, &work)?;
    checked(&project, &mut work, &head, &next)?;
    let refs = format!("{head}:refs/heads/{}", work.branch);
    let args = ["push", "--quiet", "origin", &refs];
    git_far(&project.root, &args, PATIENCE).map_err(|e| {
        io::Error::other(format!(
            "{e}\nNothing is lost. When this is solved, run it again: {} fix ship {}",
            me(),
            work.short()
        ))
    })?;
    let url = repo.pull_request(&project, &work)?;
    let mut said = vec![format!("Pull request for {}: {url}", work.all())];
    work.url = Some(url.clone());
    work.stage = Stage::Shipped;
    work.save(&project)?;
    let settings = Settings::load(project.shared.as_deref())?;
    if settings.on("auto-merge") {
        said.push(match repo.merge(&project, &work, &settings, &url, &head) {
            Ok(()) => "GitHub merges it when its checks have passed.".into(),
            Err(why) => format!("It waits for the user, because {why}. {LEAVE}"),
        });
    } else {
        said.push(format!(
            "It waits for the user to merge it, because Auto-merge is off for these fixes. {LEAVE}"
        ));
    }
    for (name, files) in others(&project, &work, &head) {
        let files = files.join(", ");
        said.push(format!(
            "It changes the same lines as {name} in {files}. Tell the user: they can't merge it before somebody has brought both together."
        ));
    }
    said.extend(leave(&project, &work, &url)?);
    work.clean(&project, true);
    Ok(said.join("\n"))
}

/// Refuse everything but the change that was checked.
fn checked(project: &Project, work: &mut Work, head: &str, next: &str) -> io::Result<()> {
    let seen = work.checker.as_ref().and_then(|c| c.change.as_deref());
    if seen == Some(&work.change(project, head)?) {
        return Ok(());
    }
    work.stage = Stage::Checking;
    work.save(project)?;
    Err(refuse(format!(
        "this is not the change that was checked. Run: {next}"
    )))
}

/// The list where somebody asked for this fix.
fn here(work: &Work) -> io::Result<Project> {
    Project::find(&work.origin).or_else(|_| Project::find(Path::new(".")))
}

/// Without GitHub the user sees the change first.
fn show(project: &Project, work: &Work, why: &io::Error) -> io::Result<String> {
    let range = format!("{}..{}", &work.base[..7], work.branch);
    let stat = git(&project.root, &["diff", "--stat", &range])?;
    Ok(format!(
        "No pull request, because {why}. Nothing was published.\nNow the user decides. Show them this change, ask whether to bring it into the branch that is checked out here, and wait for the answer:\ngit diff {range}\n{stat}\nOnly after their yes, never before it: {} fix ship {} --apply",
        me(),
        work.short()
    ))
}

/// Only the change that was checked, as one commit. This branch can be older than
/// the one that the fix starts from, and a merge would bring all the rest too.
fn merge_here(project: &Project, work: &Work) -> io::Result<String> {
    let root = &project.root;
    let folder = git(root, &["rev-parse", "--absolute-git-dir"])?;
    let why = if git(root, &["symbolic-ref", "--quiet", "HEAD"]).is_err() {
        "no branch is checked out here, so the fix would get lost. Let the user switch to the one that should have it"
    } else if BEGUN.iter().any(|it| Path::new(&folder).join(it).exists()) {
        // Giving up below must never end something that the user has begun.
        "a merge, rebase or cherry-pick is not finished here. Let the user finish it first"
    } else {
        ""
    };
    if !why.is_empty() {
        return Err(refuse(format!(
            "{why}. The fix waits on the branch {}",
            work.branch
        )));
    }
    let tree = work.passed.as_deref().unwrap_or(&work.branch).to_owned() + "^{tree}";
    let one = git::commit(root, &tree, &[&work.base], &messages(project, work)?, "")?;
    // The same change can be here already.
    let args = ["cherry-pick", "--keep-redundant-commits", &one];
    if let Err(e) = git_far(root, &args, PATIENCE) {
        let _ = git(root, &["cherry-pick", "--abort"]);
        return Err(io::Error::other(format!(
            "{e}\nNothing was changed here. The fix is still on the branch {}",
            work.branch
        )));
    }
    let here = here(work)?;
    let mut said = vec![format!("The fix for {} is in this branch now.", work.all())];
    for id in &work.ids {
        let closed = commands::close_in(&here, &[id], reason(work, id).as_deref(), false);
        said.push(closed.unwrap_or_else(|e| e.to_string()));
    }
    work.clean(project, true);
    work.delete(project)?;
    Ok(said.join("\n"))
}

/// Why an entry is closed although nothing was changed for it.
fn reason(work: &Work, id: &str) -> Option<String> {
    let (word, more) = work.fixer.as_ref()?.words.get(id)?;
    (*word == Word::Gone).then(|| more.clone())
}

/// What this commit can't be merged with as it is, and in which files: the
/// branch that it goes to, and our other open pull requests.
fn others(project: &Project, work: &Work, last: &str) -> Vec<(String, Vec<String>)> {
    let mut others = vec![(work.target.clone(), work.target.clone())];
    for other in work::all(project) {
        if other.stage == Stage::Shipped && !crate::fix::arrived(project, &other) {
            others.extend(other.url.map(|url| (other.branch, url)));
        }
    }
    others.retain(|(branch, _)| *branch != work.branch);
    let known = |(branch, name)| {
        let branch = format!("refs/remotes/origin/{branch}");
        let there = ["rev-parse", "--verify", "--quiet", &branch];
        let commit = git(&project.root, &there).ok()?;
        let files = git::collisions(&project.root, last, &commit);
        Some((name, files))
    };
    let over = |name: &str| {
        let state = name.starts_with("https://").then(|| state(project, name));
        matches!(state.flatten().as_deref(), Some("CLOSED" | "MERGED"))
    };
    let known = others.into_iter().filter_map(known);
    known
        .filter(|(name, files)| !files.is_empty() && !over(name))
        .collect()
}

/// The entry and the fix travel together. Whatever else the branch did to the
/// list was not checked, so this starts from the list as it was.
///
/// Two pull requests that change neighbours in the list collide there, although
/// both fixes are fine. Then the entry of the later one doesn't travel.
fn close_in_branch(project: &Project, work: &mut Work) -> io::Result<()> {
    let Some((list, before)) = work.travels(project) else {
        return Ok(());
    };
    let list = list.to_owned();
    let mut data = before.clone();
    for (id, raw) in work.ids.iter().zip(&work.lines) {
        data = commands::closed_in(&data, raw, reason(work, id).as_deref())?;
    }
    let (root, scratch) = (&project.root, work.scratch(project)?);
    let with =
        |data: &str, text: &str| git::with(root, &work.branch, (&list, data), text, &scratch);
    let mut last = with(
        &data,
        &format!("Close {} in the list of issues", work.all()),
    )?;
    let mut others = others(project, work, &last).into_iter();
    let stays = others.any(|(_, files)| files.contains(&list));
    if stays {
        last = with(&before, "Leave the list of issues as it was")?;
    }
    let name = format!("refs/heads/{}", work.branch);
    git(root, &["update-ref", &name, &last])?;
    work.stays = stays;
    work.save(project)
}

/// The entry goes with the pull request. This branch doesn't need its own
/// version of a line that is new.
fn leave(project: &Project, work: &Work, url: &str) -> io::Result<Vec<String>> {
    let here = here(work)?;
    let mut said = Vec::new();
    let Some((list, base)) = work.travels(project) else {
        for id in &work.ids {
            match reason(work, id) {
                Some(why) => {
                    let closed = commands::close_in(&here, &[id], Some(&why), false);
                    said.push(closed.unwrap_or_else(|e| e.to_string()));
                }
                None => said.push(format!(
                    "{} stays open until {url} is merged. It closes by itself after that.",
                    &id[..4]
                )),
            }
        }
        return Ok(said);
    };
    if !here.exists() || here.list_in_git().as_deref() != Some(list) {
        return Ok(said);
    }
    let ids = |data: &str| -> Vec<String> {
        let rows = List::read(data).rows;
        rows.into_iter().map(|row| row.id).collect()
    };
    let committed = git(&here.root, &["show", &format!("HEAD:{list}")]);
    let (base, committed) = (ids(&base), ids(&committed.unwrap_or_default()));
    let new = work.ids.iter().filter(|id| !base.contains(id));
    for id in new {
        commands::hand_over(&here, id, &work.branch)?;
        if committed.contains(id) {
            said.push(format!(
                "{} is now in the list of that branch only. Commit {list} here with your next commit.",
                &id[..4]
            ));
        }
    }
    Ok(said)
}

// ---- GitHub

struct Repo {
    host: String,
    /// `owner/name`
    name: String,
    /// What GitHub says about it.
    about: Value,
}

fn gh(dir: &Path, args: &[&str], input: &str) -> io::Result<String> {
    let mut command = Command::new("gh");
    command
        .current_dir(dir)
        .args(args)
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .env("NO_COLOR", "1");
    let out = git::run(command, input, Duration::from_secs(60)).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => io::Error::other("GitHub's command `gh` is not installed"),
        _ => e,
    })?;
    let said = git::said("gh", &out).map_err(|e| match e.to_string() {
        text if text.contains("gh auth login") => io::Error::other(
            "GitHub's command `gh` is not signed in. The user can run: gh auth login",
        ),
        _ => e,
    })?;
    Ok(said.trim().to_owned())
}

/// `https://github.com/a/b.git`, `git@github.com:a/b` and `ssh://git@host/a/b`.
/// A name without a dot is a shortcut that this user has for GitHub.
fn address(url: &str) -> Option<(String, String)> {
    let url = url.trim_end_matches('/').trim_end_matches(".git");
    let (host, path) = match url.split_once("://") {
        Some(("file", _)) => return None,
        Some((_, rest)) => rest.split_once('/')?,
        None => url.split_once(':').filter(|(host, _)| host.len() > 1)?,
    };
    let host = host.rsplit('@').next()?.split(':').next()?;
    let mut parts = path.rsplit('/');
    let (name, owner) = (parts.next()?, parts.next()?);
    let host = match host {
        host if !host.contains('.') || host.starts_with("github.com") => "github.com",
        "ssh.github.com" => "github.com",
        host => host,
    };
    (!name.is_empty() && !owner.is_empty()).then(|| (host.to_owned(), format!("{owner}/{name}")))
}

impl Repo {
    fn find(project: &Project) -> io::Result<Self> {
        // `git remote get-url` would already apply the user's shortcuts.
        let url = git(&project.root, &["config", "--get", "remote.origin.url"])
            .map_err(|_| io::Error::other("this project has no server called origin"))?;
        let (host, name) =
            address(&url).ok_or_else(|| io::Error::other("the project's server is not GitHub"))?;
        let mut repo = Self {
            host,
            name,
            about: Value::Null,
        };
        repo.about = repo.ask(project, "")?;
        if repo.about["permissions"]["push"] == false {
            return Err(io::Error::other(format!(
                "this user can't write to {}",
                repo.name
            )));
        }
        Ok(repo)
    }

    fn ask(&self, project: &Project, more: &str) -> io::Result<Value> {
        let path = format!("repos/{}{more}", self.name);
        let args = ["api", "--hostname", &self.host, &path];
        let answer = gh(&project.root, &args, "")?;
        serde_json::from_str(&answer).map_err(io::Error::from)
    }

    fn pull_request(&self, project: &Project, work: &Work) -> io::Result<String> {
        let title = title(project, work)?;
        let body = body(project, work);
        let place = format!("{}/{}", self.host, self.name);
        let at = ["--repo", &place, "--head", &work.branch];
        let create = [
            &["pr", "create", "--base", &work.target, "--title", &title][..],
            &at,
            &["--body-file", "-"],
        ];
        let made = gh(&project.root, &create.concat(), &body);
        let url = made.or_else(|e| {
            // An earlier try may have stopped right after this step.
            let find = [
                &["pr", "list", "--state", "open", "--json", "url"][..],
                &at,
                &["--jq", ".[0].url"],
            ];
            let known = gh(&project.root, &find.concat(), "").unwrap_or_default();
            if known.starts_with("https://") {
                Ok(known)
            } else {
                Err(e)
            }
        })?;
        let url = url.lines().rev().find(|line| line.starts_with("https://"));
        url.map(str::to_owned)
            .ok_or_else(|| io::Error::other("GitHub gave no address for the pull request"))
    }

    /// Let GitHub merge it. The error says what speaks against it.
    fn merge(
        &self,
        project: &Project,
        work: &Work,
        settings: &Settings,
        url: &str,
        head: &str,
    ) -> Result<(), String> {
        if !work.checker.as_ref().is_some_and(|answer| answer.witnessed) {
            return Err("only the session itself reported the verdict of the check agent".into());
        }
        if let Some(why) = &work.person {
            return Err(format!("an agent wants a person to look: {}", clean(why)));
        }
        let mut rows = work.lines.iter().filter_map(|line| Row::parse(line));
        if rows.any(|row| row.entry.critical) {
            return Err("the issue is marked as critical".into());
        }
        let passed = work.passed.as_deref().unwrap_or(head);
        let why = careful::reason(project, &work.base, passed, &settings.waits());
        if let Some(why) = why.map_err(|e| e.to_string())? {
            return Err(why);
        }
        if !self.has_checks(project, &work.target) {
            return Err(format!(
                "GitHub requires no check for changes to {}",
                work.target
            ));
        }
        let allowed = |name: &str| self.about[name] == true;
        if !allowed("allow_auto_merge") {
            return Err(
                "auto-merge is not allowed in the settings of the project on GitHub".into(),
            );
        }
        let kinds = ["squash", "merge", "rebase"];
        let names = [
            "allow_squash_merge",
            "allow_merge_commit",
            "allow_rebase_merge",
        ];
        let kind = kinds.iter().zip(names).find(|(_, name)| allowed(name));
        let kind = format!("--{}", kind.map_or("squash", |(kind, _)| kind));
        let args = [
            "pr",
            "merge",
            url,
            "--auto",
            &kind,
            "--match-head-commit",
            head,
        ];
        gh(&project.root, &args, "")
            .map(drop)
            .map_err(|e| e.to_string())
    }

    /// Whether at least one check must pass before anything reaches this branch.
    fn has_checks(&self, project: &Project, branch: &str) -> bool {
        let some = |list: &Value| list.as_array().is_some_and(|list| !list.is_empty());
        let branch = branch.replace('%', "%25").replace('#', "%23");
        let old = self.ask(project, &format!("/branches/{branch}"));
        let old = old.is_ok_and(|about| {
            let checks = &about["protection"]["required_status_checks"];
            about["protected"] == true && (some(&checks["contexts"]) || some(&checks["checks"]))
        });
        old || self
            .ask(project, &format!("/rules/branches/{branch}"))
            .is_ok_and(|rules| {
                let mut rules = rules.as_array().into_iter().flatten();
                rules.any(|rule| {
                    rule["type"] == "required_status_checks"
                        && some(&rule["parameters"]["required_status_checks"])
                })
            })
    }
}

/// `owner/name#12`, as version 3 and people write it.
fn page(pull: &str) -> Option<String> {
    let (repo, number) = pull.split_once('#')?;
    let (owner, name) = repo.split_once('/')?;
    let plain = |s: &str| {
        let fits = |b: u8| b.is_ascii_alphanumeric() || b"-_.".contains(&b);
        !s.is_empty() && !s.starts_with('-') && s.bytes().all(fits)
    };
    let number: u32 = number.parse().ok()?;
    (plain(owner) && plain(name)).then(|| format!("https://github.com/{repo}/pull/{number}"))
}

/// The address of a pull request that was written as one or as `owner/name#12`.
pub fn link(pull: &str) -> Option<String> {
    match pull.starts_with("https://") {
        true => Some(pull.to_owned()),
        false => page(pull),
    }
}

/// Several fields of a pull request at once.
pub fn about(project: &Project, url: &str, fields: &str) -> Option<Value> {
    let said = gh(&project.root, &["pr", "view", url, "--json", fields], "").ok()?;
    serde_json::from_str(&said).ok()
}

/// The branch where everything arrives in the project of this pull request.
pub fn default_branch(project: &Project, url: &str) -> Option<String> {
    let (repo, _) = url.split_once("/pull/")?;
    let args = [
        "repo",
        "view",
        repo,
        "--json",
        "defaultBranchRef",
        "--jq",
        ".defaultBranchRef.name",
    ];
    gh(&project.root, &args, "").ok()
}

/// One field of a pull request, given as an address or `owner/name#12`.
fn field(project: &Project, pull: &str, name: &str, path: &str) -> Option<String> {
    let url = link(pull)?;
    let args = ["pr", "view", &url, "--json", name, "--jq", path];
    gh(&project.root, &args, "").ok()
}

pub fn state(project: &Project, pull: &str) -> Option<String> {
    field(project, pull, "state", ".state")
}

/// The commit that a pull request became.
pub fn merged(project: &Project, pull: &str) -> Option<String> {
    let commit = field(project, pull, "mergeCommit", ".mergeCommit.oid // empty")?;
    Some(commit).filter(|commit| !commit.is_empty())
}

/// A closed pull request that nobody merged. Without an answer: no.
pub fn rejected(project: &Project, pull: &str) -> bool {
    state(project, pull).as_deref() == Some("CLOSED")
}

// ---- what others can read

/// What each commit of the fix says, and the files that it changes.
fn commits(project: &Project, work: &Work) -> io::Result<Vec<(String, Vec<String>)>> {
    let mut args = vec!["log", "--reverse", "--name-only", "--format=%x00%B%x01"];
    let own = work.own(project);
    args.extend(own.iter().map(String::as_str));
    let log = git(&project.root, &args)?;
    let parts = log.split('\0').filter_map(|part| part.split_once('\x01'));
    let lines = |files: &str| {
        let files = files.lines().filter(|file| !file.is_empty());
        files.map(str::to_owned).collect()
    };
    Ok(parts
        .map(|(text, files)| (text.trim().to_owned(), lines(files)))
        .collect())
}

/// The first commit that changes more than tests says what is right now.
fn title(project: &Project, work: &Work) -> io::Result<String> {
    let commits = commits(project, work)?;
    let real = |files: &[String]| files.iter().any(|file| !careful::is_test(file));
    let first = commits.iter().find(|(_, files)| real(files));
    let subject = first
        .or(commits.first())
        .and_then(|(text, _)| text.lines().next())
        .unwrap_or("Fix a found issue");
    let more = match work.ids.len() {
        1 => String::new(),
        n => format!(" (and {} more)", n - 1),
    };
    Ok(public(subject, project, work).replace('\n', " ") + &more)
}

fn body(project: &Project, work: &Work) -> String {
    let mut out = String::from("**The problem**\n");
    for row in work.lines.iter().filter_map(|line| Row::parse(line)) {
        let place = match row.place() {
            "" => String::new(),
            place => format!("`{}`: ", place.replace('`', "")),
        };
        out += &format!("- {place}{}\n", public(row.text(), project, work));
    }
    let said = |answer: &Option<Answer>| {
        let text = answer.as_ref().map(|answer| answer.report(&work.ids));
        public(&text.unwrap_or_default(), project, work)
    };
    out += &format!(
        "\n**The fix**\n\n{}\n\n**The check**\n\n",
        said(&work.fixer)
    );
    out += match work.checker.as_ref().is_some_and(|answer| answer.witnessed) {
        true => "A second agent, which did not write this change, tried to break it.\n\n",
        false => "The session reports this verdict of a second agent. The program did not see that agent.\n\n",
    };
    out + &said(&work.checker) + "\n\n<sub>Made with Found Issues.</sub>\n"
}

/// No folders of this computer, no keys, no mail to strangers, and no GitHub
/// issue that closes by accident.
fn public(text: &str, project: &Project, work: &Work) -> String {
    harmless(text, project, work, quiet)
}

fn harmless(text: &str, project: &Project, work: &Work, quiet: fn(&str) -> String) -> String {
    let mut text = clean_lines(text);
    let home = env::home_dir().unwrap_or_default();
    let folders = [
        (work.second(), "."),
        (work.folder.clone(), "."),
        (work.origin.clone(), "."),
        (project.root.clone(), "."),
        (home, "~"),
    ];
    // Windows can write the user's name in a short way there.
    let temporary = cfg!(windows).then(|| (env::temp_dir(), "%TEMP%"));
    for (folder, short) in folders.into_iter().chain(temporary) {
        for name in names(&slashes(&folder)) {
            text = without(&text, &name, short);
        }
    }
    let lines = text.lines().map(|line| match secret(line) {
        true => "(left out, it looks like a key)".to_owned(),
        false => quiet(line),
    });
    let mut out = String::new();
    for line in lines {
        if out.len() + line.len() > LONGEST {
            out += "…";
            break;
        }
        out += &line;
        out.push('\n');
    }
    out.trim_end().to_owned()
}

/// The other names of a folder.
fn names(folder: &str) -> Vec<String> {
    let folder = folder.trim_end_matches('/');
    if folder.len() < 4 {
        return Vec::new();
    }
    // A Mac has two names for its temporary folders.
    let mut names = vec![format!("/private{folder}"), folder.to_owned()];
    names.extend(folder.strip_prefix("/private").map(str::to_owned));
    if let Some((drive, rest)) = folder.split_once(":/") {
        // In Git Bash.
        names.push(format!("/{drive}/{rest}"));
    }
    names
}

/// How long this folder is at the start of the text, in any spelling: with both
/// kinds of slashes, in JSON, in a shell or an address, and with other capitals.
fn written(text: &str, folder: &str) -> Option<usize> {
    let mut at = 0;
    for sign in folder.chars() {
        let rest = &text[at..];
        let ways: &[&str] = match sign {
            '/' => &[r"\/", r"\\", "/", r"\"],
            ' ' => &[r"\ ", "%20", " "],
            _ => &[],
        };
        let first = rest.chars().next()?;
        at += match ways.iter().find(|way| rest.starts_with(**way)) {
            Some(way) => way.len(),
            None if ways.is_empty() && first.to_lowercase().eq(sign.to_lowercase()) => {
                first.len_utf8()
            }
            None => return None,
        };
    }
    Some(at)
}

fn without(text: &str, folder: &str, short: &str) -> String {
    // Another folder can start with the same name.
    let ends = |after: &&str| {
        let mut next = after.chars();
        match next.next() {
            Some('.') => !next.next().is_some_and(char::is_alphanumeric),
            Some(sign) => !(sign.is_alphanumeric() || "-_".contains(sign)),
            None => true,
        }
    };
    let mut out = String::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let after = written(rest, folder).map(|length| &rest[length..]);
        rest = match after.filter(ends) {
            Some(after) => {
                out += short;
                after
            }
            None => {
                out.push(first);
                &rest[first.len_utf8()..]
            }
        };
    }
    out
}

fn clean_lines(text: &str) -> String {
    text.lines().map(clean).collect::<Vec<_>>().join("\n")
}

/// What the commits of the fix say, without those that only touch the list.
fn messages(project: &Project, work: &Work) -> io::Result<String> {
    let real = |files: &[String]| files.iter().any(|file| Some(file) != work.list.as_ref());
    let texts = commits(project, work)?
        .into_iter()
        .filter_map(|(text, files)| real(&files).then_some(text));
    let text = texts.collect::<Vec<_>>().join("\n\n");
    Ok(match text.is_empty() {
        true => "Fix a found issue".into(),
        false => text,
    })
}

/// The messages of the commits go out as well. The change stays the same.
/// Says which commit is the last one.
fn clean_messages(project: &Project, work: &Work) -> io::Result<String> {
    let mut args = vec!["rev-list", "--reverse", "--topo-order"];
    let own = work.own(project);
    args.extend(own.iter().map(String::as_str));
    let commits = git(&project.root, &args)?;
    let mut new: Vec<(&str, String)> = Vec::new();
    for commit in commits.lines() {
        let show = |format| git(&project.root, &["show", "--no-patch", format, commit]);
        let old = show("--format=%B")?;
        let text = harmless(&old, project, work, |line| calling(line, None));
        let parents = show("--format=%P")?;
        let known = |parent: &str| new.iter().find(|(old, _)| *old == parent);
        if text == clean_lines(&old).trim_end() && !parents.split(' ').any(|p| known(p).is_some()) {
            continue;
        }
        let parents = parents.split_whitespace();
        let parents: Vec<_> = parents
            .map(|parent| known(parent).map_or(parent, |(_, new)| new))
            .collect();
        let who = show("--format=%an%n%ae%n%aI")?;
        let made = git::commit(&project.root, &show("--format=%T")?, &parents, &text, &who)?;
        new.push((commit, made));
    }
    let Some((old, last)) = new.last() else {
        return match commits.lines().last() {
            Some(last) => Ok(last.into()),
            None => work.head(project),
        };
    };
    let name = format!("refs/heads/{}", work.branch);
    git(&project.root, &["update-ref", &name, last, old])?;
    Ok(last.clone())
}

/// `@name` would send somebody a message, and "fixes #12" would close an issue.
fn quiet(line: &str) -> String {
    calling(line, Some("<!-- -->"))
}

/// Put something behind these signs, or leave the signs out.
fn calling(line: &str, behind: Option<&str>) -> String {
    let mut out = String::new();
    let mut code = false;
    let mut before = ' ';
    let mut signs = line.chars().peekable();
    while let Some(sign) = signs.next() {
        out.push(sign);
        code ^= sign == '`';
        let after = signs.peek().copied().unwrap_or(' ');
        let calls = match sign {
            '@' => after.is_alphanumeric() && !before.is_alphanumeric(),
            '#' => after.is_ascii_digit(),
            _ => false,
        };
        match behind {
            Some(text) if calls && !code => out.push_str(text),
            None if calls => drop(out.pop()),
            _ => (),
        }
        before = sign;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_to_write_an_address() {
        for url in [
            "https://github.com/a/b.git",
            "https://token@github.com/a/b",
            "git@github.com:a/b.git",
            "ssh://git@github.com:22/a/b.git",
            "ssh://git@ssh.github.com:443/a/b",
            "git@github.com-work:a/b.git",
            "work:a/b.git",
        ] {
            let known = Some(("github.com".to_owned(), "a/b".to_owned()));
            assert_eq!(address(url), known, "{url}");
        }
        let own = Some(("git.example.org".to_owned(), "a/b".to_owned()));
        assert_eq!(address("https://git.example.org/a/b"), own);
        for url in ["/tmp/x.git", "../x", "file:///tmp/a/b", r"C:\a\b"] {
            assert_eq!(address(url), None, "{url}");
        }
    }

    #[test]
    fn a_folder_goes_in_every_spelling() {
        let clean = |text: &str, folder| {
            let names = names(folder);
            names
                .iter()
                .fold(text.to_owned(), |text, name| without(&text, name, "~"))
        };
        for text in [
            r"C:\Users\Änn Lee\x",
            r"c:/users/änn lee\x",
            r"/c/Users/Änn\ Lee/x",
            r"C:\\Users\\Änn Lee\x",
            r"C:\/Users\/Änn Lee/x",
            "C:/Users/Änn%20Lee/x",
        ] {
            let left = clean(text, "C:/Users/Änn Lee").replace('\\', "/");
            assert_eq!(left, "~/x", "{text}");
        }
        assert_eq!(
            clean("/Users/ann, /private/Users/ann/a", "/Users/ann"),
            "~, ~/a"
        );
        assert_eq!(clean("in /var/x/a", "/private/var/x"), "in ~/a");
        // Somebody else.
        for text in ["/Users/anna/a", "/Users/ann.old/a", "/Users/ann-2"] {
            assert_eq!(clean(text, "/Users/ann"), text);
        }
        assert_eq!(clean("in /Users/ann.", "/Users/ann/"), "in ~.");
        assert_eq!(clean("a/b", "/"), "a/b");
    }

    #[test]
    fn only_a_real_pull_request_is_asked_for() {
        let url = Some("https://github.com/a/b-c.d/pull/12".to_owned());
        assert_eq!(page("a/b-c.d#12"), url);
        for wrong in [
            "b#12", "a/b#x", "a/b/c#1", "a/b;x#1", "a/b", "/b#1", "--x/a#1",
        ] {
            assert_eq!(page(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_report_calls_nobody_and_closes_nothing() {
        assert_eq!(
            quiet("fixes #12 for @ann, see `@x #3`, a@b.org and C# 5"),
            "fixes #<!-- -->12 for @<!-- -->ann, see `@x #3`, a@b.org and C# 5"
        );
        // A commit message shows such signs as they are.
        assert_eq!(calling("fixes #12, `@x`", None), "fixes 12, `x`");
    }
}
