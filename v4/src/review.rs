//! A local preflight for one user-selected issue. No commands from the ledger.
use crate::{capture::identity, project, storage, upgrade};
use reader::ledger;
use reader::parse::{contains_annotation, Entry, Status};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn blocked(reason: &str) -> Value {
    json!({"status":"blocked", "reason":reason, "permissions":[], "max_attempts":0, "background_calls":0})
}

pub fn reason(row: &Entry) -> Option<&'static str> {
    if row.status != Status::Open {
        return Some("This issue is no longer open.");
    }
    if row.hold.is_some() || row.manual.is_some() || row.autofix_failed.is_some() {
        return Some(
            "Check the hold, manual review or earlier failure before making another attempt.",
        );
    }
    if row.decide.is_some() && row.decided.is_none() {
        return Some("This issue needs a decision.");
    }
    if row.prs.is_some() || row.commits.is_some() {
        return Some("Check the linked work before starting another fix.");
    }
    if row.symptom.is_some_and(contains_annotation)
        || row.suggested.is_some_and(contains_annotation)
    {
        return Some("Check the ambiguous annotation in this record.");
    }
    // The legacy JSON contract only exposes the first size. Do not let a
    // second tag hide broader work behind a small first tag.
    if row.fix_tag == Some("large")
        || (row.fix_tag.is_some() && row.raw.matches("(fix: ").nth(1).is_some())
    {
        return Some("Clarify the scope and isolate one small, testable change first.");
    }
    None
}

pub struct Candidate {
    pub root: PathBuf,
    pub path: String,
    pub lines: std::ops::RangeInclusive<u64>,
    pub head: String,
    pub ticket: Option<String>,
    pub number: usize,
    pub symptom: String,
    /// The whole ledger line, and its file.
    pub raw: String,
    pub ledger: PathBuf,
    pub warning: Option<&'static str>,
    issue: Value,
}

// Source-only proof. Keep test definitions, repo policy and operations out
// of an automatic suggestion even when the ledger calls them small.
fn caution(row: &Entry) -> Option<&'static str> {
    if row.prs_auto.is_some() || row.commits_auto.is_some() {
        return Some("Check the unconfirmed suggestion before duplicating work.");
    }
    let path = row.summary_path?.to_ascii_lowercase();
    if path.split('/').any(|part| {
        part.starts_with('.')
            || matches!(
                part,
                "tests"
                    | "test"
                    | "spec"
                    | "specs"
                    | "fixtures"
                    | "githooks"
                    | "git-hooks"
                    | "migrations"
                    | "found-issues.md"
                    | "found-issues-archive.md"
                    | "makefile"
                    | "agents.md"
                    | "claude.md"
                    | "gemini.md"
                    | "conftest.py"
                    | "build.rs"
                    | "pyproject.toml"
                    | "setup.py"
                    | "test_helper.bash"
                    | "cargo.toml"
                    | "package.json"
            )
            || part.starts_with("test_")
            || part.starts_with("test.")
            || part.ends_with(".bats")
            || part.ends_with(".lock")
            || part.contains("_test.")
            || part.contains(".test.")
            || part.contains(".spec.")
            || part.ends_with("test.java")
            || part.ends_with("_spec.rb")
            || part.ends_with("_test.py")
            || part == "tests.py"
    }) {
        return Some("Review tests, tooling or policy changes manually.");
    }
    None
}

type Selection = Result<Candidate, &'static str>;

fn inspect(store: &storage::Ledger, row: &Entry) -> Selection {
    let root = &store.base;
    if row.raw.contains(project::unsafe_character) || row.raw.contains('\r') {
        return Err("Review invalid characters in this record first.");
    }
    if let Some(why) = reason(row) {
        return Err(why);
    }
    let (Some(path), Some(line), Some(symptom)) = (row.summary_path, row.line, row.symptom) else {
        return Err("Confirm the source location and symptom first.");
    };
    let end = row.line_end.unwrap_or(line);
    let location = row.line_end.map_or_else(
        || format!("{path}:{line}"),
        |to| format!("{path}:{line}-{to}"),
    );
    if row.path.map(reader::parse::project_path) != row.summary_path
        || line == 0
        || end < line
        || !row
            .raw
            .split_once(" — ")
            .is_some_and(|(prefix, _)| prefix.ends_with(&location))
    {
        return Err("Recheck the reported source location.");
    }
    if symptom.len() > 2048 || path.len() > 1024 || symptom.chars().any(char::is_control) {
        return Err("Inspect the full evidence locally first.");
    }
    let source = project::source(root, path, end)
        .map_err(|_| "Recheck the reported source location and file type.")?;
    let head = project::revision(root, path, source)
        .map_err(|_| "The source differs from the committed version or cannot be checked.")?;
    let warning = caution(row);
    let number = row.line_no;
    let ledger = store.file.as_ref().ok_or("Missing ledger.")?;
    let ticket = if warning.is_none() {
        Some(
            project::ticket(ledger, &head, number, row.raw)
                .map_err(|_| "Recheck the checkout and branch.")?,
        )
    } else {
        None
    };
    Ok(Candidate {
        root: root.clone(),
        path: path.to_owned(),
        lines: line..=end,
        head,
        ticket,
        number,
        symptom: symptom.to_owned(),
        raw: row.raw.to_owned(),
        ledger: ledger.clone(),
        warning,
        issue: json!({"line_no":number, "path":path, "line":line, "symptom":symptom}),
    })
}

pub fn select(number: Option<usize>) -> Selection {
    let root =
        project::writable().map_err(|_| "Review needs a writable, identifiable Git checkout.")?;
    let store = storage::Ledger::locate(Path::new("."), Some(&root))
        .map_err(|_| "Cannot safely locate this ledger.")?;
    let data = store
        .read()
        .map_err(|_| "Cannot safely read this ledger.")?;
    let jobs = upgrade::Jobs::inspect(&root)
        .map_err(|_| "3.x work unknown. Check upgrade before preparing another patch.")?;
    let base = store
        .base
        .strip_prefix(&root)
        .map_err(|_| "Checkout changed.")?;
    let mut covered = false;
    // Rank the whole ledger. Bound the expensive source checks and
    // never let a warning at the end of the file slip past early selection.
    const LIMIT: usize = 32;
    let mut queues: [Vec<Entry>; 2] = Default::default();
    let warnings = ledger::visit(&data, None, |row| {
        let queue = &mut queues[usize::from(!row.critical)];
        let include = if let Some(n) = number {
            row.line_no == n
        } else {
            queue.len() < LIMIT
                && reason(&row).is_none()
                && row.line.is_some()
                && row.summary_path.is_some()
                && caution(&row).is_none()
        };
        if include {
            if row.summary_path.is_some_and(|path| jobs.covers(base, path)) {
                covered = true;
            } else {
                queue.push(row);
            }
        }
    });
    if !warnings.is_empty() {
        return Err("Resolve conflicts or unknown statuses before preparing a fix.");
    }
    // Count matches only for the shortlist. Another copy could carry a hold
    // or an active PR. A fixed record can legitimately precede a recurrence.
    let rows = queues.into_iter().flatten().take(LIMIT).collect::<Vec<_>>();
    let mut counts: HashMap<_, usize> = rows
        .iter()
        .map(|r| (identity(r, jobs.ignore_case), 0))
        .collect();
    ledger::visit(&data, None, |row| {
        if row.status != Status::Fixed {
            if let Some(count) = counts.get_mut(&identity(&row, jobs.ignore_case)) {
                *count += 1;
            }
        }
    });
    for row in &rows {
        let result = if counts[&identity(row, jobs.ignore_case)] > 1 {
            Err("Check duplicate open or deferred records before starting work.")
        } else {
            inspect(&store, row)
        };
        if number.is_some() || result.is_ok() {
            return result;
        }
    }
    if covered {
        Err("3.x work may already cover these files. Check upgrade and the old queue first.")
    } else {
        Err("No ready source change in this batch. Select a specific issue with review N.")
    }
}

pub fn check(number: Option<usize>) -> Value {
    let candidate = match select(number) {
        Ok(v) => v,
        Err(why) => return blocked(why),
    };
    json!({
        "status":"candidate", "issue":candidate.issue, "ticket":candidate.ticket,
        "revision":candidate.head, "warning":candidate.warning, "permissions":[], "verified":null,
        "model":"current session", "effort_hint":"medium",
        "max_attempts":usize::from(candidate.ticket.is_some()), "background_calls":0,
        "next":"Confirm scope and proof. Only run approved checks on trusted code. See fix --help."
    })
}
