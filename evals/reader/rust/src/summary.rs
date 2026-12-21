//! A bounded view for a model. The full JSON command never uses this projection.
use crate::{ledger::Warnings, parse::Entry};
use serde::Serialize;

const LIMIT: usize = 5;

#[derive(Serialize)]
struct Item {
    line_no: usize,
    path: Option<String>,
    line: Option<u64>,
    line_end: Option<u64>,
    critical: bool,
    held: bool,
    needs_input: bool,
    symptom: Option<String>,
}

#[derive(Default, Serialize)]
pub struct Summary {
    open: usize,
    needs_input: usize,
    omitted: usize,
    items: Vec<Item>,
    #[serde(skip_serializing_if = "Warnings::is_empty")]
    warnings: Warnings,
}

fn clip(s: &str, mut bytes: usize) -> String {
    if s.len() <= bytes {
        return s.to_owned();
    }
    while !s.is_char_boundary(bytes) {
        bytes -= 1;
    }
    format!("{}…", &s[..bytes])
}

fn waiting(row: &Entry) -> bool {
    row.decide.is_some() && row.decided.is_none()
}

pub fn select(rows: &[Entry], path: Option<&str>, warnings: Warnings) -> Summary {
    let mut result = Summary {
        warnings,
        ..Summary::default()
    };
    let mut first = Vec::with_capacity(LIMIT + 1);
    for row in rows
        .iter()
        .filter(|r| path.is_none() || r.summary_path == path)
    {
        result.open += 1;
        result.needs_input += usize::from(waiting(row));
        // Preserve file order within a priority, including equal locations.
        let rank = (row.hold.is_some() || waiting(row), !row.critical);
        let pos = first.partition_point(|(key, _)| *key <= rank);
        if pos < LIMIT {
            first.insert(pos, (rank, row));
            first.truncate(LIMIT);
        }
    }
    result.omitted = result.open - first.len();
    // Cap bytes, not characters. Allow for escaping every quote, backslash
    // and tab. Other C0 controls are replaced when reading the ledger.
    result.items = first
        .into_iter()
        .map(|(_, row)| Item {
            line_no: row.line_no,
            path: row.summary_path.map(|s| clip(s, 96)),
            line: row.line.filter(|_| row.summary_path == row.path),
            line_end: row.line_end.filter(|_| row.summary_path == row.path),
            critical: row.critical,
            held: row.hold.is_some(),
            needs_input: waiting(row),
            symptom: row.symptom.map(|s| clip(s, 176)),
        })
        .collect();
    result
}
