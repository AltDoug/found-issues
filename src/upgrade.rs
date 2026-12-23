//! Coming from version 3: what it left on this computer and in the list.
use crate::commands;
use crate::git::git;
use crate::kept::Branches;
use crate::list::{List, Row};
use crate::name::{me, tilde};
use crate::project::Project;
use crate::settings::{everywhere, unattended, Home};
use crate::{invalid, ship, store, work};
use serde_json::Value;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread;

/// How each hook begins that version 3 wrote into the user's Codex settings.
const HOOK: &str = "env FOUND_ISSUES_HARNESS=codex ";
const SCRIPTS: [&str; 7] = [
    "session-start",
    "format-enforcer",
    "pre-branch-delete",
    "post-bash-dispatch",
    "first-touch",
    "stop-reminder",
    "prompt-nudge",
];
/// The format check that some users copied into a project's Git hooks. It refuses
/// words that version 4 allows.
const CHECK: &str = "# pre-commit.sh — git pre-commit hook (per-repo, opt-in)";
const OLD_SHORT: &str = "Run /found-issues:$ARGUMENTS";
const NEW_SHORT: &str = "---
description: Short for Found Issues
---

Use the skill found-issues, or found-issues:fix to solve something, for this: $ARGUMENTS
";

/// What one part has to say, and whether there is something to do.
type Part = Option<(String, bool)>;

pub fn run(args: &[String]) -> io::Result<String> {
    let now = match args {
        [] => false,
        [yes] if yes == "--yes" => true,
        _ => return Err(invalid()),
    };
    let mut open = false;
    let mut lines = Vec::new();
    for part in [codex(now), short(now), check(now), solved(now)] {
        match part {
            Ok(None) => (),
            Ok(Some((line, more))) => {
                lines.push(line);
                open |= more;
            }
            Err(e) => lines.push(format!("Not done: {e}")),
        }
    }
    lines.extend(rest());
    if lines.is_empty() {
        return Ok("Version 3 left nothing behind here.".into());
    }
    if open {
        lines.push(format!("After a yes of the user: {} upgrade --yes", me()));
    }
    Ok(lines.join("\n"))
}

fn user() -> PathBuf {
    env::home_dir().unwrap_or_default()
}

fn codex_home() -> PathBuf {
    let set = |name| env::var_os(name).filter(|value| !value.is_empty());
    let home = set("CODEX_HOME").or_else(|| set("FOUND_ISSUES_CODEX_HOME"));
    home.map_or_else(|| user().join(".codex"), PathBuf::from)
}

fn folders(path: &Path) -> impl Iterator<Item = PathBuf> {
    let all = fs::read_dir(path).into_iter().flatten().flatten();
    all.map(|entry| entry.path()).filter(|path| path.is_dir())
}

/// The newest copy that Codex has is still an old one.
fn codex_is_old(home: &Path) -> bool {
    let copies = folders(&home.join("plugins/cache"))
        .flat_map(|market| folders(&market.join("found-issues")).collect::<Vec<_>>());
    let version = |copy: PathBuf| copy.file_name()?.to_str()?.split('.').next()?.parse().ok();
    let newest = copies.filter_map(version).max();
    newest.is_some_and(|major: u32| major < 4)
}

/// The settings without our old hooks, and how many there were. Codex knows the
/// others by their place, so these stay in line.
fn without_hooks(text: &str) -> io::Result<(String, usize)> {
    let mut all: Value = serde_json::from_str(text)?;
    let mut count = 0;
    let old = |hook: &Value| {
        hook["command"]
            .as_str()
            .is_some_and(|c| c.starts_with(HOOK))
    };
    if let Some(events) = all.get_mut("hooks").and_then(Value::as_object_mut) {
        events.retain(|_, groups| {
            let before = count;
            let Some(groups) = groups.as_array_mut() else {
                return true;
            };
            groups.retain_mut(|group| {
                let Some(hooks) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
                    return true;
                };
                let all = hooks.len();
                hooks.retain(|hook| !old(hook));
                count += all - hooks.len();
                all == hooks.len() || !hooks.is_empty()
            });
            before == count || !groups.is_empty()
        });
    }
    Ok((serde_json::to_string_pretty(&all)? + "\n", count))
}

fn codex(now: bool) -> io::Result<Part> {
    let home = codex_home();
    let file = home.join("hooks.json");
    let text = store::read(&file)?;
    if !text.contains(HOOK) {
        return Ok(None);
    }
    if codex_is_old(&home) {
        let line = "Codex still has version 3 and its hooks. Update the plugin there first.";
        return Ok(Some((line.into(), false)));
    }
    let (new, count) = without_hooks(&text)?;
    let name = tilde(&file);
    if !now {
        let line = format!("{count} hooks of version 3 are still in {name}. They do nothing any more, but Codex starts them.");
        return Ok(Some((line, true)));
    }
    let copy = home.join("hooks.json.before-found-issues-4");
    if !copy.exists() {
        fs::copy(&file, &copy)?;
    }
    store::update(&file, "", |old| match old == text {
        true => Ok((new, ())),
        false => Err(io::Error::other(format!(
            "{name} has just changed. Try again"
        ))),
    })?;
    // Only what version 3 wrote. A folder with something else in it stays.
    let scripts = home.join("found-issues/hooks");
    for script in SCRIPTS {
        let _ = fs::remove_file(scripts.join(format!("{script}.sh")));
    }
    let _ = fs::remove_dir(&scripts);
    let _ = fs::remove_dir(home.join("found-issues"));
    let line = format!(
        "Removed {count} old hooks from {name}. The file as it was: {}. Codex can ask to approve other hooks in there again.",
        tilde(&copy)
    );
    Ok(Some((line, false)))
}

/// The short command `/fi`, which some users had made for them.
fn short(now: bool) -> io::Result<Part> {
    let file = user().join(".claude/commands/fi.md");
    if !store::read(&file)?.contains(OLD_SHORT) {
        return Ok(None);
    }
    if !now {
        let line = "The short command /fi still calls commands of version 3.";
        return Ok(Some((line.into(), true)));
    }
    store::update(&file, "", |_| Ok((NEW_SHORT.into(), ())))?;
    Ok(Some(("/fi works with version 4 now.".into(), false)))
}

fn check(now: bool) -> io::Result<Part> {
    let Ok(project) = work::here() else {
        return Ok(None);
    };
    let path = git(
        &project.root,
        &["rev-parse", "--git-path", "hooks/pre-commit"],
    )?;
    let file = project.root.join(path.trim());
    let text = fs::read(&file).unwrap_or_default();
    if String::from_utf8_lossy(&text).lines().nth(1) != Some(CHECK) {
        return Ok(None);
    }
    let name = tilde(&file);
    if !now {
        let line = format!("{name} is the format check of version 3. It can refuse a commit now.");
        return Ok(Some((line, true)));
    }
    let aside = file.with_file_name("pre-commit.version-3");
    fs::rename(&file, &aside)?;
    let line = format!(
        "The old format check no longer runs. It is now {}.",
        tilde(&aside)
    );
    Ok(Some((line, false)))
}

/// Where version 3 would close an entry: its pull request is merged, or its
/// commit is in the default branch.
fn arrived(project: &Project, rows: &[&Row]) -> Vec<String> {
    let pulls: Vec<_> = rows.iter().filter_map(|row| row.tag("PR")).collect();
    let mut merged: BTreeMap<&str, bool> = pulls.into_iter().map(|pull| (pull, false)).collect();
    thread::scope(|all| {
        for (pull, state) in &mut merged {
            all.spawn(move || *state = ship::state(project, pull).as_deref() == Some("MERGED"));
        }
    });
    let branches = Branches::read(project).map(|branches| branches.default);
    let branches = branches.unwrap_or_default();
    let there = |commit: &str| {
        let hex = commit.len() > 6 && commit.bytes().all(|b| b.is_ascii_hexdigit());
        let inside = |branch: &String| {
            let args = ["merge-base", "--is-ancestor", commit, branch];
            git(&project.root, &args).is_ok()
        };
        hex && branches.iter().any(inside)
    };
    let solved = rows.iter().filter(|row| {
        row.tag("PR").is_some_and(|pull| merged[pull]) || row.tag("commit").is_some_and(there)
    });
    solved.map(|row| row.id.clone()).collect()
}

fn solved(now: bool) -> io::Result<Part> {
    let Ok(project) = work::here() else {
        return Ok(None);
    };
    if project.home == Home::Off || project.shared.is_none() {
        return Ok(None);
    }
    let data = store::read(&project.list)?;
    let list = List::read(&data);
    let today = commands::today();
    let open = list.rows.iter().filter(|row| row.open(&today));
    let open: Vec<_> = open
        .filter(|row| row.tag("PR").is_some() || row.tag("commit").is_some())
        .collect();
    let ids = arrived(&project, &open);
    if ids.is_empty() {
        return Ok(None);
    }
    let names: Vec<_> = ids.iter().map(|id| &id[..4]).collect();
    let names = names.join(", ");
    if !now {
        let line = format!("Solved and merged, but still open in the list: {names}.");
        return Ok(Some((line, true)));
    }
    for id in &ids {
        // Somebody merged it, also if it is critical.
        commands::close_in(&project, &[id], None, false)
            .or_else(|_| commands::close_in(&project, &[id], None, true))?;
    }
    let commit = match project.list_in_git() {
        Some(list) => format!(" Commit {list} in a branch or with your next change."),
        None => String::new(),
    };
    Ok(Some((format!("Closed {names}.{commit}"), false)))
}

/// What only matters for going back.
fn rest() -> Option<String> {
    let state = user().join(".claude/found-issues");
    let cache = user().join(".cache/found-issues");
    let there = [&state, &cache].into_iter().filter(|path| path.is_dir());
    let names: Vec<_> = there.map(|path| tilde(path)).collect();
    if names.is_empty() {
        return None;
    }
    let jobs: usize = folders(&state.join("autofix"))
        .map(|project| fs::read_dir(project.join("queue")).map_or(0, Iterator::count))
        .sum();
    let waiting = match jobs {
        0 => String::new(),
        n => format!(
            " {n} automatic fixes were still waiting there. Their issues are open in the lists."
        ),
    };
    Some(format!(
        "Version 3 kept its own notes in {}. They are only needed to go back to it, so the user can delete them at any time.{waiting}",
        names.join(" and ")
    ))
}

/// Once on each computer, for the first session that somebody watches.
pub fn welcome(call: &str) -> Option<String> {
    let old = [
        user().join(".claude/found-issues"),
        codex_home().join("found-issues/hooks"),
    ];
    if !old.iter().any(|path| path.is_dir()) || unattended() {
        return None;
    }
    let mark = everywhere().ok()?.with_file_name("version-4");
    if mark.exists() {
        return None;
    }
    store::update(&mark, "", |_| Ok((commands::today() + "\n", ()))).ok()?;
    Some(format!(
        "\nVersion 4 of Found Issues has replaced version 3 on this computer. Tell the user once, in two or three plain sentences: The list stays as it is. Two skills replace the 14 commands, found-issues and found-issues:fix, and plain words are enough. Nothing runs in the background any more, and Auto-fix and Auto-merge are off until the user switches them on. Then offer to tidy up what version 3 left: `{call}upgrade`"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_old_hooks_go() {
        let text = r#"{"version": 1, "hooks": {
            "Stop": [{"hooks": [{"type": "command", "command": "env FOUND_ISSUES_HARNESS=codex '/x/stop-reminder.sh'"}]}],
            "PostToolUse": [
                {"matcher": "Bash", "hooks": [
                    {"type": "command", "command": "/mine/found-issues/hooks/a.sh"},
                    {"type": "command", "command": "env FOUND_ISSUES_HARNESS=codex '/x/first-touch.sh'"}]},
                {"matcher": "x", "hooks": [{"command": "env FOUND_ISSUES_HARNESS=codex '/x/a b.sh'"}]},
                {"matcher": "empty", "hooks": []}],
            "Mine": []}}"#;
        let (new, count) = without_hooks(text).unwrap();
        assert_eq!(count, 3);
        let expected = r#"{"version": 1, "hooks": {
            "PostToolUse": [
                {"matcher": "Bash", "hooks": [{"type": "command", "command": "/mine/found-issues/hooks/a.sh"}]},
                {"matcher": "empty", "hooks": []}],
            "Mine": []}}"#;
        let read = |text| serde_json::from_str::<Value>(text).unwrap();
        assert_eq!(read(&new), read(expected));
        assert_eq!(without_hooks(&new).unwrap(), (new.clone(), 0));
        assert!(without_hooks("{ damaged").is_err());
    }
}
