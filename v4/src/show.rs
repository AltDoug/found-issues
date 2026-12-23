//! The list for reading. An agent gets short lines with IDs, a script JSON.
use crate::commands::{clean, title, today, waiting};
use crate::list::{is_id, List, Row};
use crate::name::me;
use crate::project::Project;
use crate::settings::Home;
use crate::{invalid, store};
use reader::ledger;
use reader::parse::{split_tags, Status};
use std::io;
use std::path::Path;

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

fn line(list: &List, row: &Row) -> String {
    let mark = match (row.entry.critical, row.asks()) {
        (true, _) => "[critical] ",
        (_, true) => "[waits for the user] ",
        _ => "",
    };
    format!("{}  {mark}{}", list.short(row), title(row))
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
    let project = Project::find(Path::new("."))?;
    if project.home == Home::Off {
        return Ok("Found Issues is off in this project.".into());
    }
    let data = store::read(&project.list)?;
    let list = List::read(&data);
    let today = today();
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
        out += &line(&list, row);
    }
    if rows.len() > limit {
        out += &format!(
            "\n{} more. Show all with --all, or one file with: {} list FILE",
            rows.len() - limit,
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

/// A file, or everything in a folder.
fn matches(file: &str, wanted: &str) -> bool {
    let wanted = wanted.trim_end_matches('/');
    let rest = file.strip_prefix(wanted);
    wanted.is_empty() || rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// The full 3.x contract, for scripts.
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
    let project = Project::find(Path::new("."))?;
    let data = ledger::normalize(store::read(&project.list)?);
    let mut out = Vec::new();
    ledger::write_json(&mut out, &data, filter)?;
    String::from_utf8(out).map_err(io::Error::other)
}

pub fn show(words: &[String]) -> io::Result<String> {
    let project = Project::find(Path::new("."))?;
    let data = store::read(&project.list)?;
    let list = List::read(&data);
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
        out.extend(found.into_iter().map(|row| whole(&list, row)));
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
