//! Found Issues keeps a project's list of noticed problems and leads the way of
//! a fix. It runs no model. It talks to a server only about a fix, to start or
//! publish it and to see what became of its pull request, and only through the
//! user's own `git` and `gh`.
mod answers;
mod brief;
mod calm;
mod careful;
mod commands;
mod counter;
mod fix;
mod folders;
mod git;
mod hook;
mod kept;
mod list;
mod merge;
mod name;
mod observe;
mod project;
mod pulls;
mod settings;
mod ship;
mod show;
mod store;
mod turn;
mod upgrade;
mod work;

use std::env;
use std::io::{self, Write};
use std::process::ExitCode;

const HELP: &str = "Found Issues keeps a list of problems that were noticed along the way.

  found-issues                       What is open
  found-issues list [FILE]           The same for a file or folder. Add --later, --closed or --all
  found-issues show ID               One entry with everything known about it
  found-issues log 'path/file:line — what happens, and what should happen'
                                     Record a problem. The place can also be a file or a topic
  found-issues close ID ['reason']   It is solved. Use this in the branch of the fix
  found-issues reopen ID             It is not solved after all
  found-issues later ID ['2027-01-31' or 'reason']
  found-issues ask ID 'question'     Only the user can decide this
  found-issues answer ID 'answer'
  found-issues merge                 Settle a merge conflict in the list
  found-issues restore ID            Bring back an entry from a deleted branch, or forget ID
  found-issues settings              What is switched on, which models, and where the list lives
  found-issues upgrade               Tidy up what version 3 left behind

  found-issues fix                   What is being fixed, and what waits in line
  found-issues fix start ID...       Reserve and get the text for the fix agent
  found-issues fix next ID           The next step after an agent has ended
  found-issues fix ship ID           Publish the change that passed the check
  found-issues fix stop ID           Give up and free the issue

Use log --critical for something urgent. The user closes such an entry: close ID --by-user.
Use log --wait for something that Auto-fix leaves to the user.
For scripts: found-issues list --json [--status open|deferred|fixed|all]
For a status line: found-issues status [--format row|segment|plain] [--cwd FOLDER]";

/// What to do instead of a command of version 3.
fn before(word: &str) -> Option<&'static str> {
    Some(match word {
        "sync" | "annotate-pr" | "annotate-commit" | "unannotate" | "resolve" => {
            "An entry closes in the branch of its fix: close ID"
        }
        "promote" => {
            "Entries of a deleted branch come back in the next session, or with: restore ID"
        }
        "defer" => "Now: later ID 'reason'",
        "promote-deferred" => "Now: reopen ID",
        "decide" => "Now: answer ID 'answer'",
        "archive" => "The list shows only what is open, so nothing has to be moved away",
        "autofix" => "Now: settings auto-fix on",
        "install-statusline" => "An existing counter keeps working. The command for it: status",
        word if ["setup", "doctor", "install-", "uninstall"]
            .iter()
            .any(|start| word.starts_with(start)) =>
        {
            "There is nothing to install or repair. What version 3 left: upgrade"
        }
        _ => return None,
    })
}

pub fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "unknown command or options. See: found-issues --help",
    )
}

/// What version 3 wanted to know when an issue was recorded.
const OLD: [&str; 3] = ["--fix", "--decide", "--manual"];

fn record(words: &[&str]) -> io::Result<String> {
    if words.iter().any(|word| OLD.contains(word)) {
        let text = "these options of `log` belong to version 3. Now only: log 'path/file:line — what happens, and what should happen'. For something only the user can decide, then: ask ID 'question'";
        return Err(io::Error::new(io::ErrorKind::InvalidInput, text));
    }
    let has = |name| words.contains(&name);
    let known = ["--critical", "--wait"];
    let rest: Vec<_> = words.iter().filter(|word| !known.contains(word)).collect();
    match rest.as_slice() {
        [text] if !text.starts_with("--") => commands::log(has("--critical"), has("--wait"), text),
        _ => Err(invalid()),
    }
}

fn run(args: &[String]) -> io::Result<String> {
    let words: Vec<_> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] => show::list(&[]),
        ["list", ..] => show::list(&args[1..]),
        ["show", _, ..] => show::show(&args[1..]),
        ["log", more @ ..] if !more.iter().any(|word| ["--help", "-h"].contains(word)) => {
            record(more)
        }
        ["close", _, ..] => commands::close(&args[1..]),
        ["reopen", id] => commands::reopen(id),
        ["later", id] => commands::later(id, None),
        ["later", id, why] => commands::later(id, Some(why)),
        ["ask", id, question] => commands::ask(id, question),
        ["answer", id, answer] => commands::answer(id, answer),
        ["merge"] => commands::merge(),
        ["restore", id] => commands::restore(id, false),
        ["forget", id] => commands::restore(id, true),
        ["settings", ..] => commands::settings(&args[1..]),
        ["fix", ..] => fix::run(&args[1..]),
        ["status", ..] => counter::status(&args[1..]),
        ["upgrade", ..] => upgrade::run(&args[1..]),
        ["help" | "--help" | "-h", ..] | [_, "--help" | "-h"] => Ok(HELP.into()),
        ["version" | "--version"] => Ok(format!("found-issues {}", env!("CARGO_PKG_VERSION"))),
        // A session that was open during the upgrade still has the old hooks. A
        // refusal would make them ask for the removal of this program.
        ["annotate-pr" | "annotate-commit", .., "--hook-auto"] => Ok(String::new()),
        [word, ..] if before(word).is_some() => {
            let instead = before(word).unwrap_or_default();
            let text = format!("`{word}` belongs to version 3. {instead}");
            Err(io::Error::new(io::ErrorKind::InvalidInput, text))
        }
        _ => Err(invalid()),
    }
}

fn main() -> ExitCode {
    let args: Result<Vec<_>, _> = env::args_os()
        .skip(1)
        .map(|arg| arg.into_string())
        .collect();
    if let Ok([first, rest @ ..]) = args.as_deref() {
        if first == "hook" {
            hook::run(rest.first().map(String::as_str), io::stdout().lock());
            return ExitCode::SUCCESS;
        }
    }
    let result = args.map_err(|_| invalid()).and_then(|args| run(&args));
    match result.and_then(|answer| writeln!(io::stdout().lock(), "{}", answer.trim_end())) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("found-issues: {e}");
            if e.kind() == io::ErrorKind::PermissionDenied {
                eprintln!("This command needs Git's folder or the user's settings. A sandbox can keep both closed.");
            }
            ExitCode::from(if e.kind() == io::ErrorKind::InvalidInput {
                2
            } else {
                1
            })
        }
    }
}
