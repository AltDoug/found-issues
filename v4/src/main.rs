//! Local preview. Only explicit recording and tracking choices write project state.
mod auto;
mod capture;
mod context;
mod doctor;
mod fix;
mod project;
mod reminders;
mod review;
mod storage;
mod upgrade;

use reader::{ledger, parse::Status, summary};
use std::env;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

const HELP: &str = "Found Issues

  found-issues                             Show this checkout's open issues
  found-issues list --path src/reader.py   Show only issues for that file
  found-issues log 'src/reader.py:4 — expected three rows, got two'
  found-issues review 3                    Check issue #3 before preparing a patch
  found-issues review next                 Suggest one ready issue without running tests
  found-issues fix --help                  Check a proposed fix on private copies
  found-issues autofix --help              Turn one issue into a tested pull request
  found-issues doctor [--codex]            Check setup and legacy permissions
  found-issues upgrade [--track-only]      Check 3.x work or remember tracking only

Use --critical before the log entry for urgent issues. Give a project-relative
path and a real line. Nothing starts on its own, and nothing is ever merged.
Use --page 2 with list for the next five. For scripts, use list --summary
[--path FILE] [--page N] or list --json [--status
open|fixed|deferred|all]. The full array is unbounded.";

#[derive(Default)]
struct View<'a> {
    file: Option<&'a str>,
    status: Option<&'a str>,
    json: bool,
    summary: bool,
    page: Option<usize>,
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "check arguments with found-issues --help",
    )
}

impl<'a> View<'a> {
    fn parse(args: &'a [String]) -> io::Result<Self> {
        let mut v = Self::default();
        let mut args = args.iter().map(String::as_str);
        while let Some(arg) = args.next() {
            match arg {
                "--json" if !v.json => v.json = true,
                "--summary" if !v.summary => v.summary = true,
                "--page" if v.page.is_none() => {
                    let n = args.next().ok_or_else(invalid)?;
                    let page = n.parse::<usize>().map_err(|_| invalid())?;
                    if page == 0 || page.to_string() != n {
                        return Err(invalid());
                    }
                    v.page = Some(page);
                }
                "--path" if v.file.is_none() => {
                    v.file = Some(
                        args.next()
                            .filter(|s| !s.starts_with("--"))
                            .ok_or_else(invalid)?,
                    )
                }
                "--status" if v.status.is_none() => {
                    v.status = Some(args.next().ok_or_else(invalid)?)
                }
                _ if arg.starts_with("--status=") && v.status.is_none() => {
                    v.status = Some(&arg[9..])
                }
                _ if arg.starts_with("--path=") && v.file.is_none() => v.file = Some(&arg[7..]),
                _ => return Err(invalid()),
            }
        }
        v.file = v.file.map(reader::parse::project_path);
        if (v.json && (v.summary || v.file.is_some() || v.page.is_some()))
            || (!v.json && v.status.is_some())
            || v.file.is_some_and(|p| !project::relative(p))
        {
            return Err(invalid());
        }
        Ok(v)
    }
}

fn show(result: &summary::Summary, page: usize, mut out: impl Write) -> io::Result<()> {
    if result.open == 0 && result.warnings.is_empty() {
        writeln!(out, "No open issues.")?;
    } else {
        writeln!(
            out,
            "{} open · {} need input",
            result.open, result.needs_input
        )?;
    }
    for item in &result.items {
        let location = item
            .path
            .as_deref()
            .or(item.label.as_deref())
            .unwrap_or("Project");
        let line = item.line.map(|n| format!(":{n}")).unwrap_or_default();
        let what = item.symptom.as_deref().unwrap_or("(missing description)");
        let flag = if item.held {
            " [held]"
        } else if item.needs_input {
            " [needs input]"
        } else if item.critical {
            " [critical]"
        } else {
            ""
        };
        writeln!(out, "  #{}{flag} {location}{line} — {what}", item.line_no)?;
        if let Some(why) = item.blocked {
            writeln!(out, "    {why}")?;
        }
    }
    if result.omitted > 0 {
        writeln!(
            out,
            "{} more · use --page {} with the same filters.",
            result.omitted,
            page + 1
        )?;
    }
    if !result.warnings.is_empty() {
        writeln!(
            out,
            "Incomplete list. Check the ledger for conflicts or unknown statuses."
        )?;
    }
    writeln!(out, "{}", auto::mode())?;
    if project::flag(Path::new("."), "found-issues.autofix").unwrap_or(false) {
        let hint = if project::root()
            .and_then(|root| upgrade::pending(&root))
            .unwrap_or(false)
        {
            " Use upgrade to check existing 3.x work."
        } else {
            ""
        };
        writeln!(
            out,
            "Automatic work stays paused in 4.x. Existing 3.x workers can still run.{hint}"
        )?;
    }
    Ok(())
}

fn list(view: View, mut out: impl Write) -> io::Result<()> {
    let filter = match view.status.unwrap_or("open") {
        "all" => None,
        value => Some(Status::from_name(value).ok_or_else(invalid)?),
    };
    let store = storage::Ledger::locate(Path::new("."), None)?;
    let mut data = ledger::normalize(store.read()?);
    if !view.json && data.contains(project::unsafe_character) {
        data = data.replace(project::unsafe_character, "�");
    }
    if view.json {
        ledger::write_json(&mut out, &data, filter)?;
    } else {
        let page = view.page.unwrap_or(1);
        let matches = project::path_matcher(&store.base);
        let result = summary::matching(&data, page, review::reason, |name| {
            view.file
                .is_none_or(|file| name.is_some_and(|path| matches(path, file)))
        });
        if page > 1 && result.items.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "no issues on that page",
            ));
        }
        if !view.summary {
            return show(&result, page, out);
        }
        serde_json::to_writer(&mut out, &result)?;
    }
    writeln!(out)
}

fn run(args: &[String], mut out: impl Write) -> io::Result<()> {
    match args {
        [] => list(View::default(), out),
        [cmd] if cmd == "doctor" => doctor::report(false, out),
        [cmd] if cmd == "upgrade" => upgrade::report(false, out),
        [cmd, choice] if cmd == "upgrade" && choice == "--track-only" => upgrade::report(true, out),
        [cmd, host] if cmd == "doctor" && host == "--codex" => doctor::report(true, out),
        [cmd] if cmd == "hook" => {
            context::emit(out);
            Ok(())
        }
        [cmd, option] if cmd == "fix" && option == "--help" => writeln!(out, "{}", fix::HELP),
        [cmd, rest @ ..] if cmd == "fix" => writeln!(out, "{}", fix::run(rest)?),
        [cmd, option] if cmd == "autofix" && option == "--help" => writeln!(out, "{}", auto::HELP),
        [cmd, rest @ ..] if cmd == "autofix" => auto::run(rest, out),
        [cmd, next] if cmd == "review" && next == "next" => {
            writeln!(out, "{}", review::check(None))
        }
        [cmd, number] if cmd == "review" => {
            let n = number
                .parse::<usize>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(invalid)?;
            writeln!(out, "{}", review::check(Some(n)))
        }
        [cmd] if matches!(cmd.as_str(), "--help" | "-h" | "help") => writeln!(out, "{HELP}"),
        [cmd] if cmd == "--version" => writeln!(out, "found-issues {}", env!("CARGO_PKG_VERSION")),
        [cmd, rest @ ..] if cmd == "list" => list(View::parse(rest)?, out),
        [cmd, rest @ ..] if cmd == "log" => {
            let (critical, text) = match rest {
                [text] => (false, text),
                [flag, text] if flag == "--critical" => (true, text),
                _ => return Err(invalid()),
            };
            writeln!(out, "{}", capture::record(critical, text)?)
        }
        _ => Err(invalid()),
    }
}

fn main() -> ExitCode {
    let args = env::args_os()
        .skip(1)
        .map(|s| s.into_string().map_err(|_| invalid()))
        .collect::<io::Result<Vec<_>>>();
    let mut out = io::BufWriter::new(io::stdout().lock());
    match args
        .and_then(|a| run(&a, &mut out))
        .and_then(|()| out.flush())
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("found-issues: {e}");
            ExitCode::from(if e.kind() == io::ErrorKind::InvalidInput {
                2
            } else {
                1
            })
        }
    }
}
