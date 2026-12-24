//! The list for reading. An agent gets short lines with IDs, a script JSON.
use crate::commands::{clean, title, today, waiting};
use crate::list::{is_id, List, Row};
use crate::name::me;
use crate::project::Project;
use crate::settings::Home;
use crate::{fix, invalid, store, work};
use reader::parse::{split_tags, Entry, Status};
use serde::Serialize;
use std::io;

const AT_ONCE: usize = 40;

/// Critical first, then what can be worked on, then what waits for an answer.
fn order(row: &Row) -> u8 {
    match (row.entry.critical, row.asks()) {
        (true, _) => 0,
        (false, false) => 1,
        (false, true) => 2,
    }
}

pub fn counts(list: &List, today: &str) -> (usize, usize, usize) {
    let open = list.rows.iter().filter(|row| row.open(today));
    let asks = open.clone().filter(|row| row.asks()).count();
    let later = list.rows.iter().filter(|row| row.later(today)).count();
    (open.count(), asks, later)
}

fn line(list: &List, row: &Row, state: Option<&String>) -> String {
    let mark = match (row.entry.critical, row.asks()) {
        (true, _) => "[critical] ",
        (_, true) => "[waits for the user] ",
        _ => "",
    };
    // Somebody with version 3, or by hand.
    let pull = || row.tag("PR").map(|pull| format!("[in {}]", clean(pull)));
    let state = state.cloned().or_else(pull);
    let state = state.map(|state| state + " ").unwrap_or_default();
    format!("{}  {mark}{state}{}", list.short(row), title(row))
}

pub fn list(args: &[String]) -> io::Result<String> {
    if args.iter().any(|arg| arg == "--json") {
        return json(args);
    }
    let (mut file, mut all, mut kind) = (None, false, "open");
    for arg in args {
        match arg.as_str() {
            "--all" => all = true,
            "--later" => kind = "later",
            "--closed" => kind = "closed",
            word if !word.starts_with("--") && file.is_none() => file = Some(word),
            _ => return Err(invalid()),
        }
    }
    let project = work::here()?;
    if project.home == Home::Off {
        return Ok("Found Issues is off in this project.".into());
    }
    fix::close_arrived(&project, false);
    let data = store::read(&project.list)?;
    let list = List::read(&data);
    let today = today();
    let states = fix::states(&project, &list);
    let cwd = crate::project::real(&std::env::current_dir()?)?;
    let wanted = file.map(|word| crate::observe::file(&project, &cwd, word));
    let wanted = wanted.transpose()?.map(|file| file.to_lowercase());
    let mut rows: Vec<_> = list
        .rows
        .iter()
        .filter(|row| match kind {
            "later" => row.later(&today),
            "closed" => row.entry.status == Status::Fixed,
            _ => row.open(&today),
        })
        .filter(|row| {
            wanted
                .as_ref()
                .is_none_or(|file| matches(&row.file(), file))
        })
        .collect();
    rows.sort_by_key(|row| order(row));
    let (open, asks, later) = counts(&list, &today);
    let mut out = match (kind, file) {
        ("open", None) => {
            let mut head = match open {
                0 => "No open issues.".to_owned(),
                n => format!("{n} open"),
            };
            if asks > 0 {
                head += &format!(" · {}", waiting(asks));
            }
            if later > 0 {
                head += &format!(" · {later} for later");
            }
            head
        }
        (kind, file) => {
            let place = file.map(|f| format!(" for {f}")).unwrap_or_default();
            format!("{} {kind}{place}", rows.len())
        }
    };
    let limit = if all { usize::MAX } else { AT_ONCE };
    for row in rows.iter().take(limit) {
        out += "\n";
        out += &line(&list, row, states.get(&row.id));
    }
    if rows.len() > limit {
        out += &format!(
            "\n{} more. Show all with --all, or one file with: {} list FILE",
            rows.len() - limit,
            me()
        );
    }
    let ready =
        |row: &&Row| !row.asks() && !states.contains_key(&row.id) && row.tag("PR").is_none();
    if kind == "open" && rows.iter().any(ready) {
        out += &format!(
            "\nWhen the user wants one solved, use a fix agent and a check agent: {} fix start ID",
            me()
        );
    }
    if list.conflicts > 0 {
        out += &format!(
            "\nThe list has a merge conflict, so entries are missing here. Settle it: {} merge",
            me()
        );
    }
    Ok(out)
}

/// The counter for a status line, as version 3 had it.
pub fn status(args: &[String]) -> io::Result<String> {
    let (mut format, mut folder) = ("segment", None);
    let mut words = args.iter().map(String::as_str);
    while let Some(word) = words.next() {
        let (name, value) = match word.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (word, words.next()),
        };
        match (name, value) {
            ("--format", Some(value @ ("segment" | "plain"))) => format = value,
            ("--cwd", Some(value)) => folder = Some(value).filter(|value| !value.is_empty()),
            _ => return Err(invalid()),
        }
    }
    let here = folder.map_or_else(std::env::current_dir, |dir| Ok(dir.into()));
    let project = here.and_then(|dir: std::path::PathBuf| Project::find(&dir));
    // A line that is drawn all the time never complains.
    let Some(project) = project.ok().filter(|p| p.exists() && !p.quiet()) else {
        return Ok(String::new());
    };
    let data = store::read(&project.list)?;
    let list = List::read(&data);
    let today = today();
    let states = fix::states(&project, &list);
    let open: Vec<_> = list.rows.iter().filter(|row| row.open(&today)).collect();
    let in_pull = |row: &Row| {
        let published = states
            .get(&row.id)
            .is_some_and(|it| it.starts_with("[solved"));
        published || row.tag("PR").is_some()
    };
    let count = |wanted: &dyn Fn(&Row) -> bool| open.iter().filter(|row| wanted(row)).count();
    let critical = count(&|row| row.entry.critical);
    let pulls = count(&in_pull);
    let other = count(&|row| !row.entry.critical && !in_pull(row));
    let word = match (critical + pulls, other) {
        (0, 1) => "issue",
        (0, _) => "issues",
        _ => "other",
    };
    let parts = [
        (critical, format!("{critical} critical"), "1;31"),
        (other, format!("{other} {word}"), "31"),
        (pulls, format!("{pulls} in PR"), "33"),
        (
            counts(&list, &today).1,
            format!("❓{}", counts(&list, &today).1),
            "36",
        ),
    ];
    let parts = parts.into_iter().filter(|(count, ..)| *count > 0);
    Ok(match format {
        "plain" => {
            let parts: Vec<_> = parts.map(|(_, text, _)| text).collect();
            match parts.is_empty() {
                true => "0 open".into(),
                false => parts.join(" · "),
            }
        }
        _ => {
            let colored = parts.map(|(_, text, color)| format!("\x1b[{color}m{text}\x1b[0m"));
            let parts: Vec<_> = colored.collect();
            match parts.is_empty() {
                true => String::new(),
                false => format!(" | {}", parts.join(" · ")),
            }
        }
    })
}

/// A file, or everything in a folder.
fn matches(file: &str, wanted: &str) -> bool {
    let wanted = wanted.trim_end_matches('/');
    let rest = file.strip_prefix(wanted);
    wanted.is_empty() || rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// What scripts get: the names of 3.x, and the ID.
#[derive(Serialize)]
struct Named<'a> {
    id: String,
    #[serde(flatten)]
    entry: Entry<'a>,
}

fn json(args: &[String]) -> io::Result<String> {
    let args: Vec<_> = args
        .iter()
        .map(String::as_str)
        .filter(|a| *a != "--json")
        .collect();
    let status = match args.as_slice() {
        [] => "open",
        ["--status", status] => status,
        [one] => one.strip_prefix("--status=").ok_or_else(invalid)?,
        _ => return Err(invalid()),
    };
    let filter = match status {
        "all" => None,
        status => Some(Status::from_name(status).ok_or_else(invalid)?),
    };
    let data = store::read(&work::here()?.list)?;
    let rows = List::read(&data).rows.into_iter();
    let rows: Vec<_> = rows
        .filter(|row| filter.is_none_or(|status| row.entry.status == status))
        .map(|Row { entry, id }| Named { id, entry })
        .collect();
    serde_json::to_string(&rows).map_err(io::Error::from)
}

pub fn show(words: &[String]) -> io::Result<String> {
    let project = work::here()?;
    let data = store::read(&project.list)?;
    let list = List::read(&data);
    let states = fix::states(&project, &list);
    let mut out = Vec::new();
    for word in words {
        let word = word.trim_start_matches('#');
        let found: Vec<_> = list
            .rows
            .iter()
            .filter(|row| is_id(word) && row.id.starts_with(word))
            .collect();
        if found.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("no issue {word}. All IDs: {} list", me()),
            ));
        }
        out.extend(found.into_iter().map(|row| {
            let state = states.get(&row.id).map(|state| format!("\n{state}"));
            whole(&list, row) + &state.unwrap_or_default()
        }));
    }
    Ok(out.join("\n\n"))
}

fn whole(list: &List, row: &Row) -> String {
    let status = match row.entry.status {
        Status::Open => "open",
        Status::Deferred => "for later",
        Status::Fixed => "closed",
    };
    let critical = if row.entry.critical {
        " · critical"
    } else {
        ""
    };
    let date = row.entry.date.unwrap_or("no date");
    let mut out = format!(
        "{} · {status}{critical} · {date} · {}\n{}",
        list.short(row),
        row.place(),
        row.text()
    );
    let (_, rest) = Status::prefix(row.entry.raw).unwrap_or((Status::Open, ""));
    for (key, value) in split_tags(rest).1 {
        let name = match key {
            "suggested" => "Suggested",
            "decide" => "Question for the user",
            "decided" => "The user's answer",
            "until" => "Comes back",
            "reason" | "closure" => "Reason",
            "hold" => "On hold",
            other => other,
        };
        out += &format!("\n{name}: {value}");
    }
    let lines: Vec<_> = out.lines().map(clean).collect();
    lines.join("\n")
}
