//! Append exactly one observed defect. Never rewrite or retag older records.
use crate::{project, storage};
use reader::{ledger, parse};
use std::borrow::Cow;
use std::io::{self, Write};
use std::path::Path;

fn validate(root: &Path, text: &str, raw: &str) -> io::Result<()> {
    let bad = || io::Error::other("use 'path:line — observed symptom' without annotations");
    if text.chars().any(char::is_control)
        || text.contains(project::unsafe_character)
        || text.trim() != text
        || parse::contains_annotation(text)
    {
        return Err(bad());
    }
    let (location, symptom) = text.split_once(" — ").ok_or_else(bad)?;
    let (name, number) = location.rsplit_once(':').ok_or_else(bad)?;
    let line = number.parse().map_err(|_| bad())?;
    let entry = parse::parse(1, raw).ok_or_else(bad)?;
    if entry.summary_path != Some(name)
        || entry.line != Some(line)
        || entry.symptom != Some(symptom)
        || symptom.is_empty()
        || symptom.trim() != symptom
        || number != line.to_string()
        || entry.suggested.is_some()
    {
        return Err(bad());
    }
    project::source(root, name, line).map(drop)
}

pub fn record(critical: bool, text: &str) -> io::Result<&'static str> {
    if text.len() > 2048 {
        return Err(io::Error::other(
            "keep the location and symptom within 2048 bytes",
        ));
    }
    let root = project::writable()?;
    let ignore_case = project::flag(&root, "core.ignorecase")?;
    let mark = if critical { " [!]" } else { "" };
    let today = time::OffsetDateTime::now_utc().date();
    let text = parse::project_path(text);
    let raw = format!("- [open]{mark} {today} {text}");
    let ledger = storage::Ledger::locate(Path::new("."), Some(&root))?;
    validate(&ledger.base, text, &raw)?;
    let mut file = ledger.append()?;
    let data = storage::contents(&file, storage::MAX)?;
    let new = identity(
        &parse::parse(1, &raw).expect("validated entry"),
        ignore_case,
    );
    let mut duplicate = false;
    let warnings = ledger::visit(&data, None, |old| {
        if !duplicate && old.status != parse::Status::Fixed {
            duplicate = identity(&old, ignore_case) == new;
        }
    });
    if !warnings.is_empty() || data.contains('\0') {
        return Err(io::Error::other(
            "resolve conflicts or unrecognized records before logging",
        ));
    }
    if duplicate {
        return Ok("Already recorded. No changes.");
    }
    let eol = if data.contains("\r\n") { "\r\n" } else { "\n" };
    let prefix = if data.is_empty() {
        "# Found issues\n\n"
    } else if data.ends_with('\n') {
        ""
    } else {
        eol
    };
    let addition = format!("{prefix}{raw}{eol}");
    if (data.len() + addition.len()) as u64 > storage::MAX {
        return Err(io::Error::other(
            "addition would exceed the 32 MiB ledger limit",
        ));
    }
    file.write_all(addition.as_bytes())?;
    file.sync_all()?;
    Ok("Recorded. No fix scheduled.")
}

// Like 3.x, use the first cited line even if a range was supplied. Compare
// the entire symptom so two different problems on one line stay separate.
pub fn identity<'a>(
    row: &parse::Entry<'a>,
    ignore_case: bool,
) -> (Option<Cow<'a, str>>, Option<u64>, Option<&'a str>) {
    (
        row.summary_path.map(|p| project::path_key(p, ignore_case)),
        row.line,
        row.symptom,
    )
}
