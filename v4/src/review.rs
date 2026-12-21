//! A local preflight for one user-selected issue. No commands from the ledger.
use crate::{project, storage};
use reader::ledger;
use reader::parse::{contains_annotation, Entry, Status};
use serde_json::{json, Value};
use std::path::Path;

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

pub fn check(number: usize) -> Value {
    let Ok(root) = project::writable() else {
        return blocked("Review needs a writable, identifiable Git checkout.");
    };
    let Ok(store) = storage::Ledger::locate(Path::new("."), Some(&root)) else {
        return blocked("Cannot safely locate this ledger.");
    };
    let Ok(data) = store.read() else {
        return blocked("Cannot safely read this ledger.");
    };
    let root = store.base;
    let mut selected = None;
    let warnings = ledger::visit(&data, None, |row| {
        if row.line_no == number {
            selected = Some(row);
        }
    });
    if !warnings.is_empty() {
        return blocked("Resolve conflicts or unknown statuses before preparing a fix.");
    }
    let Some(row) = selected.as_ref() else {
        return blocked("Select a current issue from the list.");
    };
    if row.raw.contains(project::unsafe_character) || row.raw.contains('\r') {
        return blocked("Review invalid characters in this record first.");
    }
    if let Some(why) = reason(row) {
        return blocked(why);
    }
    let (Some(path), Some(line), Some(symptom)) = (row.summary_path, row.line, row.symptom) else {
        return blocked("Confirm the source location and symptom first.");
    };
    let end = row.line_end.unwrap_or(line);
    if row.path != row.summary_path || line == 0 || end < line {
        return blocked("Recheck the reported source location.");
    }
    let Ok(source) = project::source(&root, path, end) else {
        return blocked("Recheck the reported source location and file type.");
    };
    let Ok(head) = project::revision(&root, path, source) else {
        return blocked("The source differs from the committed version or cannot be checked.");
    };
    let warning = (row.prs_auto.is_some() || row.commits_auto.is_some())
        .then_some("Check the unconfirmed suggestion before duplicating work.");
    if symptom.len() > 2048 || path.len() > 1024 || symptom.chars().any(char::is_control) {
        return blocked("Inspect the full evidence locally first.");
    }
    json!({
        "status":"candidate",
        "issue":{"line_no":number, "path":path, "line":line, "symptom":symptom},
        "revision":head, "warning":warning, "permissions":[], "verified":null,
        "model":"current session", "effort_hint":"medium", "max_attempts":1, "background_calls":0,
        "next":"Confirm a small scope and clean baseline. Reproduce the reported failure on the original, then rerun the same check and baseline on the isolated patch."
    })
}
