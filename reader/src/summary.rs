//! A bounded view for a model. The full JSON command never uses this projection.
use crate::{
    ledger::{self, Warnings},
    parse::{Entry, Status},
};
use serde::Serialize;

const LIMIT: usize = 5;

#[derive(Serialize)]
pub struct Item {
    pub line_no: usize,
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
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

fn item(row: &Entry, blocked: Option<&'static str>) -> Item {
    // Cap bytes at character boundaries and allow for JSON escaping.
    let numbered = row.summary_path == row.path.map(crate::parse::project_path);
    Item {
        line_no: row.line_no,
        path: row.summary_path.map(|s| clip(s, 96)),
        label: row.label.map(|s| clip(s, 96)),
        line: row.line.filter(|_| numbered),
        line_end: row.line_end.filter(|_| numbered),
        critical: row.critical,
        held: row.hold.is_some(),
        needs_input: waiting(row),
        symptom: row.symptom.map(|s| clip(s, 176)),
        blocked,
    }
}

pub fn page(
    data: &str,
    path: Option<&str>,
    number: usize,
    reason: fn(&Entry) -> Option<&'static str>,
) -> Summary {
    let path = path.map(crate::parse::project_path);
    matching(data, number, reason, |name| path.is_none() || path == name)
}

pub fn matching(
    data: &str,
    number: usize,
    reason: fn(&Entry) -> Option<&'static str>,
    matches: impl Fn(Option<&str>) -> bool,
) -> Summary {
    let mut result = Summary::default();
    let offset = number.saturating_sub(1).saturating_mul(LIMIT);
    let rank = |row: &Entry, blocked: bool| {
        let paused = row.hold.is_some() || waiting(row) || blocked;
        2 * usize::from(paused) + usize::from(!row.critical)
    };

    // The first page uses a single pass. For later pages count the rows to
    // skip in each priority, using the same in-memory snapshot both times.
    let mut skip = [0usize; 4];
    if offset != 0 {
        ledger::visit(data, Some(Status::Open), |row| {
            if matches(row.summary_path) {
                skip[rank(&row, reason(&row).is_some())] += 1;
            }
        });
        let mut remaining = offset;
        for count in &mut skip {
            *count = remaining.min(*count);
            remaining -= *count;
        }
    }

    let mut groups: [Vec<_>; 4] = Default::default();
    result.warnings = ledger::visit(data, Some(Status::Open), |row| {
        if !matches(row.summary_path) {
            return;
        }
        result.open += 1;
        result.needs_input += usize::from(waiting(&row));
        let blocked = reason(&row);
        let index = rank(&row, blocked.is_some());
        if skip[index] > 0 {
            skip[index] -= 1;
        } else if groups[index].len() < LIMIT {
            groups[index].push(item(&row, blocked));
        }
    });
    result.items = groups.into_iter().flatten().take(LIMIT).collect();
    result.omitted = result
        .open
        .saturating_sub(offset)
        .saturating_sub(result.items.len());
    result
}
