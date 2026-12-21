//! A bounded view for a model. The full JSON command never uses this projection.
use crate::{ledger::Warnings, parse::Entry};
use serde::Serialize;

const LIMIT: usize = 5;

#[derive(Serialize)]
pub struct Item {
    pub line_no: usize,
    pub path: Option<String>,
    pub line: Option<u64>,
    pub line_end: Option<u64>,
    pub critical: bool,
    pub held: bool,
    pub needs_input: bool,
    pub symptom: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocked: Option<&'static str>,
}

#[derive(Default, Serialize)]
pub struct Summary {
    pub open: usize,
    pub needs_input: usize,
    pub omitted: usize,
    pub items: Vec<Item>,
    #[serde(skip_serializing_if = "Warnings::is_empty")]
    pub warnings: Warnings,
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
    page(rows, path, warnings, 1, |_| None)
}

pub fn page(
    rows: &[Entry],
    path: Option<&str>,
    warnings: Warnings,
    number: usize,
    reason: fn(&Entry) -> Option<&'static str>,
) -> Summary {
    let mut result = Summary {
        warnings,
        ..Summary::default()
    };
    let offset = number.saturating_sub(1).saturating_mul(LIMIT);
    let mut groups: [Vec<_>; 4] = Default::default();
    for row in rows
        .iter()
        .filter(|r| path.is_none() || r.summary_path == path)
    {
        result.open += 1;
        result.needs_input += usize::from(waiting(row));
        // Preserve file order within a priority, including equal locations.
        let paused = row.hold.is_some() || waiting(row) || reason(row).is_some();
        let rank = 2 * usize::from(paused) + usize::from(!row.critical);
        groups[rank].push(row);
    }
    // Cap bytes, not characters. Allow for escaping every quote, backslash
    // and tab. Other C0 controls are replaced when reading the ledger.
    result.items = groups
        .into_iter()
        .flatten()
        .skip(offset)
        .take(LIMIT)
        .map(|row| Item {
            line_no: row.line_no,
            path: row.summary_path.map(|s| clip(s, 96)),
            line: row.line.filter(|_| row.summary_path == row.path),
            line_end: row.line_end.filter(|_| row.summary_path == row.path),
            critical: row.critical,
            held: row.hold.is_some(),
            needs_input: waiting(row),
            symptom: row.symptom.map(|s| clip(s, 176)),
            blocked: reason(row),
        })
        .collect();
    result.omitted = result
        .open
        .saturating_sub(offset)
        .saturating_sub(result.items.len());
    result
}
