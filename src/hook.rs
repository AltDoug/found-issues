//! What a session hears without asking. Only numbers, IDs and places: text from
//! the list may come from anybody and must not look like an instruction.
use crate::commands::{clean, today, waiting};
use crate::git::git;
use crate::list::{List, Row};
use crate::observe::HOW;
use crate::project::{real, Project};
use crate::settings::Home;
use crate::show::counts;
use crate::{fix, kept, store, turn, upgrade, work};
use reader::parse::project_path;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::env;
use std::io::{self, Read, Write};
use std::ops::RangeInclusive;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const NEAR: u64 = 3;

/// A folder without a list and without Git is not a project. Neither is a home
/// folder that is kept in Git.
fn counts_as_project(project: &Project) -> bool {
    let home = env::home_dir().and_then(|home| real(&home).ok());
    project.exists() || (project.shared.is_some() && home.as_ref() != Some(&project.root))
}

fn start(project: &Project, name: &str, whole: bool) -> io::Result<Option<String>> {
    if !counts_as_project(project) || project.quiet() {
        return Ok(None);
    }
    if whole {
        fix::close_arrived(project, false);
    }
    let data = store::read(&project.list)?;
    let list = List::read(&data);
    let (open, asks, _) = counts(&list, &today());
    let mut text = String::from("Found Issues is on in this project");
    if whole {
        text += &match open {
            0 => ": no open issues".to_owned(),
            n => format!(": {n} open"),
        };
        if asks > 0 {
            text += &format!(", {}", waiting(asks));
        }
    }
    text += &format!(".\nWhen you notice a real problem outside your task, record it once and go on:\n`{name} {HOW}`\nDo not fix it yourself. Do not record guesses, matters of taste, secrets or security holes. ");
    if !whole {
        text += "Put those in your report.";
        return Ok(Some(text));
    }
    text += "Tell the user about those.\n";
    // Write a long path only once.
    let (with, call) = match name.contains('/') {
        true => (" with the same program", String::new()),
        false => ("", format!("{name} ")),
    };
    let place = match project.home {
        Home::Private => "",
        _ => " in the same branch",
    };
    text += &format!("When your change fixes a recorded issue, close it{place}{with}: `{call}close ID` (IDs: `{call}list`)");
    text += &turn::hint(project).unwrap_or_default();
    if list.conflicts > 0 {
        text += &format!("\nThe list has a merge conflict. Settle it: `{call}merge`.");
    }
    let lost = kept::missing(project);
    if !lost.is_empty() {
        let ids: Vec<_> = lost.iter().take(5).map(|id| &id[..4]).collect();
        text += &format!(
            "\nRecorded earlier and now in no branch: {}. Ask the user: `{call}restore ID` or `{call}forget ID`.",
            ids.join(", ")
        );
    }
    text += &upgrade::welcome(&call).unwrap_or_default();
    Ok(Some(text))
}

/// Lines that a commit replaced or added, for each file under both names.
type Touched = Vec<(String, RangeInclusive<u64>)>;

fn touched(diff: &str) -> Touched {
    let mut out = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut inside = 0;
    for line in diff.lines() {
        if inside > 0 {
            // Content can look like a header. Count it instead of reading it.
            inside -= u64::from(line.starts_with(['+', '-']));
            continue;
        }
        if line.starts_with("diff --git ") {
            names.clear();
        } else if let Some(name) = line
            .strip_prefix("--- a/")
            .or_else(|| line.strip_prefix("+++ b/"))
        {
            names.push(name.trim_end_matches('\t').to_owned());
        } else if let Some(rest) = line.strip_prefix("@@ -") {
            let Some((spans, _)) = rest.split_once(" @@") else {
                continue;
            };
            let Some((old, new)) = spans.split_once(" +") else {
                continue;
            };
            for span in [old, new] {
                let (first, count) = span.split_once(',').unwrap_or((span, "1"));
                let (Ok(first), Ok(count)) = (first.parse::<u64>(), count.parse::<u64>()) else {
                    continue;
                };
                inside += count;
                let last = first + count.max(1) - 1;
                for name in &names {
                    out.push((name.clone(), first.saturating_sub(NEAR)..=last + NEAR));
                }
            }
        }
    }
    out
}

/// The words of a shell command, quotes removed. Good enough to find a folder.
fn words(command: &str) -> Vec<String> {
    let mut all = vec![String::new()];
    let mut quote = None;
    for sign in command.chars() {
        match (quote, sign) {
            (Some(open), _) if open == sign => quote = None,
            (None, '"' | '\'') => quote = Some(sign),
            (None, _) if sign.is_whitespace() || ";&|()".contains(sign) => all.push(String::new()),
            _ => all.last_mut().expect("one word").push(sign),
        }
    }
    all.retain(|word| !word.is_empty());
    all
}

/// `git -C DIR commit` and `cd DIR && git commit` work somewhere else.
fn folder(cwd: &Path, command: &str) -> PathBuf {
    let words = words(command);
    let before = words.iter().position(|word| word == "commit");
    let mut dir = cwd.to_owned();
    for pair in words[..before.unwrap_or(0)].windows(2) {
        if matches!(&*pair[0], "cd" | "-C") {
            dir.push(&pair[1]);
        }
    }
    if dir.is_dir() {
        dir
    } else {
        cwd.to_owned()
    }
}

/// `[main 1a2b3c4] text` is how Git reports a new commit.
fn reported(answer: &str) -> Vec<&str> {
    let parts = answer.split('[').skip(1);
    let ids = parts.filter_map(|part| part.split(']').next()?.rsplit(' ').next());
    ids.filter(|id| id.len() >= 7 && id.bytes().all(|b| b.is_ascii_hexdigit()))
        .collect()
}

/// The commits that this command made, and nothing if it isn't sure.
fn fresh(project: &Project, answer: &str) -> io::Result<Vec<String>> {
    let log = git(&project.root, &["log", "--max-count=9", "--format=%H %ct"])?;
    let log: Vec<_> = log
        .lines()
        .filter_map(|line| line.split_once(' '))
        .collect();
    let said = reported(answer);
    let mut found: Vec<_> = log
        .iter()
        .filter(|(id, _)| said.iter().any(|short| id.starts_with(short)))
        .map(|(id, _)| (*id).to_owned())
        .collect();
    // A quiet commit. The newest one is probably this one.
    if let (true, Some((id, time))) = (said.is_empty(), log.first()) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = now.map_or(0, |since| since.as_secs());
        let just = time.parse().is_ok_and(|time| now.saturating_sub(time) < 60);
        found.extend(just.then(|| (*id).to_owned()));
    }
    Ok(found)
}

/// What to say about a command and what it answered.
fn committed(command: &str, answer: &str, cwd: &Path, name: &str) -> io::Result<Option<String>> {
    if !command.contains("commit") {
        return Ok(None);
    }
    let dir = folder(cwd, command);
    let project = Project::find(&dir)?;
    // Our own agents know what they are working on.
    if work::is_copy(&project.root) {
        return Ok(None);
    }
    if !project.exists() || project.home == Home::Off || project.quiet() {
        return Ok(None);
    }
    let data = store::read(&project.list)?;
    let list = List::read(&data);
    let today = today();
    let prefix = project
        .base
        .strip_prefix(&project.root)
        .map(crate::project::slashes)
        .unwrap_or_default();
    let path = |row: &Row| {
        let path = project_path(row.entry.path.filter(|_| row.entry.line.is_some())?);
        // One path outside the project would make Git refuse all of them.
        let inside = |part: Component| matches!(part, Component::Normal(_) | Component::CurDir);
        if !Path::new(path).components().all(inside) {
            return None;
        }
        Some(match prefix.as_str() {
            "" => path.to_owned(),
            prefix => format!("{prefix}/{path}"),
        })
    };
    let open: Vec<_> = list.rows.iter().filter(|row| row.open(&today)).collect();
    let paths: BTreeSet<_> = open.iter().filter_map(|row| path(row)).collect();
    if paths.is_empty() {
        return Ok(None);
    }
    let commits = fresh(&project, answer)?;
    let Some(first) = commits.last() else {
        return Ok(None);
    };
    // Ask for these files only. A commit can be very large.
    let mut args = vec![
        "show",
        "--format=",
        "--unified=0",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        // Otherwise Git can start itself in a submodule, without the two above.
        "--submodule=short",
        "--src-prefix=a/",
        "--dst-prefix=b/",
    ];
    args.extend(commits.iter().map(String::as_str));
    args.push("--");
    args.extend(paths.iter().map(String::as_str));
    let touched = touched(&git(&project.root, &args)?);
    let hit = |row: &Row| {
        let first = row.entry.line.unwrap_or_default();
        let last = row.entry.line_end.unwrap_or(first);
        let path = path(row);
        touched.iter().any(|(name, lines)| {
            Some(name) == path.as_ref() && first <= *lines.end() && last >= *lines.start()
        })
    };
    let mut rows: Vec<_> = open.into_iter().filter(|row| hit(row)).collect();
    if let (Some(path), false) = (project.list_in_git(), rows.is_empty()) {
        // Who recorded an issue a minute ago needs no reminder of it.
        let before =
            git(&project.root, &["show", &format!("{first}~1:{path}")]).unwrap_or_default();
        let before = List::read(&before);
        rows.retain(|row| before.rows.iter().any(|old| old.id == row.id));
    }
    if rows.is_empty() {
        return Ok(None);
    }
    let lines: String = rows
        .iter()
        .take(3)
        .map(|row| {
            // Only what was found in the commit. The rest of the place is text.
            let line = row.entry.line.unwrap_or_default();
            let end = row.entry.line_end.map(|end| format!("-{end}"));
            let path = row.entry.path.map(project_path).unwrap_or_default();
            format!(
                "\n{}  {}:{line}{}",
                list.short(row),
                clean(path),
                end.unwrap_or_default()
            )
        })
        .collect();
    let add = match project.list_in_git() {
        Some(_) => " and add that to the commit",
        None => "",
    };
    Ok(Some(format!(
        "Found Issues: this commit changed lines of a recorded issue that is still open:{lines}\nRead it with `{name} show ID`. If the commit solves it, run `{name} close ID`{add}. Otherwise ignore this."
    )))
}

/// Antigravity spells its events differently. There a subagent is a conversation
/// of its own, and what it answers is a message to the one that started it. That
/// one goes on with it at once, before the event for the end of the subagent.
fn antigravity(event: &Value) -> Option<Value> {
    let cwd = real(Path::new(event["cwd"].as_str()?)).ok()?;
    let me = event["conversationId"].as_str()?;
    let helps = event["rootConversationId"]
        .as_str()
        .is_some_and(|root| root != me);
    let name = || crate::name::for_shell(Some("agy"));
    let call = &event["toolCall"];
    let args = &call["args"];
    match (event["hookEventName"].as_str()?, call["name"].as_str()) {
        ("SessionStart", _) => {
            if helps && fix::is_helper(me, &cwd) {
                return None;
            }
            let text = start(&Project::find(&cwd).ok()?, &name(), !helps).ok()??;
            Some(json!({"injectSteps": [{"systemMessage": {"systemMessage": text}}]}))
        }
        // Another type of agent can have instructions of its own.
        ("PostToolUse", Some("invoke_subagent")) if args["TypeName"] == "self" => {
            // `"conversationId":  "291ca06b-…"` in a text for people.
            let said = event["result"].as_str()?;
            let id = said.split("\"conversationId\"").nth(1)?.split('"').nth(1)?;
            fix::ordered(args["Prompt"].as_str()?, id, me, &cwd).ok()?;
            None
        }
        ("PreToolUse", Some("send_message")) => {
            let to = args["Recipient"].as_str()?;
            let text = args["Message"].as_str()?;
            let root = event["rootConversationId"].as_str()?;
            fix::written_to(to, me, root, &cwd).ok()?;
            let more = fix::sent(text, me, to, root, &cwd).ok()??;
            let more = format!("{more}\nIf you are still working, finish that first and send one report at the end.");
            Some(json!({"decision": "deny", "reason": more}))
        }
        ("PostToolUse", Some("run_command")) => {
            let said = event["result"].as_str()?;
            let text = committed(args["CommandLine"].as_str()?, said, &cwd, &name()).ok()??;
            Some(json!({"overwriteResult": format!("{}\n\n{text}", said.trim_end())}))
        }
        _ => None,
    }
}

fn reply(event: &Value, host: Option<&str>) -> Option<Value> {
    if event.get("hookEventName").is_some() {
        return antigravity(event);
    }
    let kind = event["hook_event_name"].as_str()?;
    let cwd = real(Path::new(event["cwd"].as_str()?)).ok()?;
    let agent = event["agent_type"].as_str().unwrap_or_default();
    let ours = agent.strip_prefix("found-issues:");
    if kind == "SubagentStop" {
        let text = event["last_assistant_message"].as_str()?;
        // Codex has no agents from a plugin. There the answer itself counts.
        let ours = ours.or((host == Some("codex")).then_some(""))?;
        let more = fix::ended(ours, text, &cwd).ok()??;
        // Asking once is help, asking for ever is not.
        let again = event["stop_hook_active"] == true;
        return (!again).then(|| json!({"decision": "block", "reason": more}));
    }
    let name = crate::name::for_shell(host);
    let text = match kind {
        // After a resume the text is still in the conversation.
        "SessionStart" if matches!(event["source"].as_str(), Some("resume" | "fork")) => None,
        "SessionStart" => start(&Project::find(&cwd).ok()?, &name, true).ok()?,
        // These can't write, or have a different job.
        "SubagentStart"
            if ours.is_some()
                || matches!(
                    agent,
                    "Explore" | "Plan" | "statusline-setup" | "claude-code-guide"
                ) =>
        {
            None
        }
        "SubagentStart" => start(&Project::find(&cwd).ok()?, &name, false).ok()?,
        "PostToolUse" => {
            let command = event["tool_input"]["command"].as_str()?;
            committed(command, &event["tool_response"].to_string(), &cwd, &name).ok()?
        }
        _ => None,
    }?;
    Some(json!({"hookSpecificOutput": {"hookEventName": kind, "additionalContext": text}}))
}

/// Never hold up the user's work, whatever arrives here.
pub fn run(host: Option<&str>, mut out: impl Write) {
    const LIMIT: u64 = 4 * 1024 * 1024;
    // A 3.x helper has a job of its own.
    if env::var("FOUND_ISSUES_AUTOFIX_CHILD").as_deref() == Ok("1") {
        return;
    }
    let mut bytes = Vec::new();
    if io::stdin().take(LIMIT).read_to_end(&mut bytes).is_err() {
        return;
    }
    let answer = serde_json::from_slice(&bytes)
        .ok()
        .and_then(|event| reply(&event, host));
    if let Some(answer) = answer {
        let _ = writeln!(out, "{answer}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_commit_is_read_from_what_git_said() {
        assert_eq!(reported("[main 1a2b3c4] Fix [x]"), ["1a2b3c4"]);
        assert_eq!(
            reported("[20261223] ok\n[a/b (root-commit) 1a2b3c4d] First"),
            ["20261223", "1a2b3c4d"]
        );
        assert!(reported("nothing to commit [yet]").is_empty());
    }

    #[test]
    fn changed_lines_are_counted_and_not_guessed_from_content() {
        let diff = "diff --git a/x.py b/x.py\n--- a/x.py\n+++ b/x.py\n@@ -10,2 +10 @@ def a\n--- a/fake.py\n-old\n+new\n@@ -30,0 +29,2 @@\n+one\n+two\ndiff --git a/gone b/gone\n--- a/gone\n+++ /dev/null\n@@ -1 +0,0 @@\n-x\n";
        let seen = touched(diff);
        assert!(seen.contains(&("x.py".into(), 7..=14)));
        assert!(seen.contains(&("x.py".into(), 26..=33)));
        assert!(seen
            .iter()
            .all(|(name, _)| name == "x.py" || name == "gone"));
    }

    #[test]
    fn a_commit_can_happen_in_another_folder() {
        let here = env::temp_dir();
        let dir = crate::store::tests::Folder::new();
        let there = dir.0.to_str().unwrap();
        assert_eq!(folder(&here, "git commit -m x"), here);
        assert_eq!(folder(&here, &format!("git -C '{there}' commit")), dir.0);
        assert_eq!(
            words("git -C \"a b\"/c  -m 'x; \"y'; z"),
            ["git", "-C", "a b/c", "-m", "x; \"y", "z"]
        );
        for command in [
            "cd DIR && git commit",
            "export A=1; cd DIR&&git commit -m 'cd /'",
            "(cd DIR && git commit)",
            "cd / && git -C DIR commit",
        ] {
            let command = command.replace("DIR", there);
            assert_eq!(folder(&here, &command), dir.0, "{command}");
        }
        assert_eq!(folder(&here, "cd /nowhere/x; git commit"), here);
    }
}
