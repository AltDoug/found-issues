use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Open,
    Deferred,
    Fixed,
}

impl Status {
    pub fn prefix(raw: &str) -> Option<(Self, &str)> {
        let (name, rest) = raw.strip_prefix("- [")?.split_once(']')?;
        Some((Self::from_name(name)?, rest))
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "open" => Some(Self::Open),
            "deferred" => Some(Self::Deferred),
            "fixed" => Some(Self::Fixed),
            _ => None,
        }
    }
}

// A record describes Markdown. No field grants permission to act.
#[derive(Serialize)]
pub struct Entry<'a> {
    pub line_no: usize,
    pub status: Status,
    pub critical: bool,
    pub date: Option<&'a str>,
    pub path: Option<&'a str>,
    /// Everything between the date and the dash, as written.
    #[serde(skip)]
    pub place: &'a str,
    // The full JSON contract reports the first token of an unnumbered
    // location. File recall cannot safely match a prefix of a spaced path.
    #[serde(skip)]
    pub summary_path: Option<&'a str>,
    // A legacy file:symbol can also mean repo:file. Keep the spelling for
    // display, separate from file matching and repair selection.
    #[serde(skip)]
    pub(crate) label: Option<&'a str>,
    pub line: Option<u64>,
    pub line_end: Option<u64>,
    pub symptom: Option<&'a str>,
    pub suggested: Option<&'a str>,
    pub prs: Option<String>,
    pub prs_auto: Option<String>,
    pub prs_closed: Option<String>,
    pub commits: Option<String>,
    pub commits_auto: Option<String>,
    pub commits_stale: Option<String>,
    pub verified: Option<&'a str>,
    pub fixed_date: Option<&'a str>,
    pub renamed_from: Option<&'a str>,
    pub mute_until: Option<&'a str>,
    pub fix_tag: Option<&'a str>,
    pub decide: Option<&'a str>,
    pub decided: Option<&'a str>,
    pub manual: Option<&'a str>,
    pub until: Option<&'a str>,
    pub autofix_failed: Option<&'a str>,
    pub hold: Option<&'a str>,
    pub raw: &'a str,
}

fn nonempty(s: &str) -> Option<&str> {
    (!s.is_empty()).then_some(s)
}

fn date(s: &[u8]) -> bool {
    s.len() == 10
        && s.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            _ => c.is_ascii_digit(),
        })
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())
}

fn range(spec: &str) -> Option<(&str, Option<&str>)> {
    match spec.split_once('-') {
        Some((a, b)) if digits(a) && digits(b) => Some((a, Some(b))),
        None if digits(spec) => Some((spec, None)),
        _ => None,
    }
}

fn numbered(text: &str) -> Option<(&str, &str, Option<&str>)> {
    let (path, spec) = text.rsplit_once(':')?;
    let mut specs = spec.split(',');
    let (a, b) = range(specs.next()?)?;
    (!path.is_empty() && !path.contains(": ") && specs.all(|s| range(s).is_some()))
        .then_some((path, a, b))
}

// Keep 3.x's first location for "a:1 + b:2", comma lists and "path symbol ~range".
// A plus in an ordinary spaced filename is not a separator.
fn location(text: &str) -> (Option<&str>, Option<u64>, Option<u64>) {
    let token = text.split_ascii_whitespace().next().unwrap_or("");
    let first = text.split_once(" + ").and_then(|(left, right)| {
        numbered(right)?;
        numbered(left)
    });
    if let Some((path, a, b)) = first.or_else(|| numbered(text)).or_else(|| numbered(token)) {
        return (Some(path), a.parse().ok(), b.and_then(|n| n.parse().ok()));
    }
    match token.split_once(':') {
        Some((_, rest)) if !rest.contains(['/', '.']) => (None, None, None),
        _ => (nonempty(token), None, None),
    }
}

// Project lookups accept the leading ./ produced by legacy tools. Do not
// resolve parents or follow links. Keep the literal path for full JSON.
pub fn project_path(path: &str) -> &str {
    let relative = path.trim_start_matches("./");
    if relative.is_empty() || relative.starts_with('/') {
        path
    } else {
        relative
    }
}

// In a file request, a suffix with spaces can be part of the filename.
// Only a complete numeric location or a legacy ~range disambiguates it.
fn summary_path<'a>(place: &'a str, path: Option<&'a str>) -> Option<&'a str> {
    let suffix = place.strip_prefix(path?).unwrap_or_default();
    if !suffix.contains(char::is_whitespace)
        || suffix
            .split_ascii_whitespace()
            .next_back()
            .and_then(|s| s.strip_prefix('~'))
            .and_then(range)
            .is_some()
    {
        path
    } else {
        nonempty(place)
    }
}

fn valid_pr(value: &str) -> bool {
    fn part(s: &str) -> bool {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
    }
    let Some((repo, number)) = value.split_once('#') else {
        return false;
    };
    digits(number)
        && repo
            .split_once('/')
            .is_some_and(|(o, r)| part(o) && part(r))
}

fn valid_commit(value: &str) -> bool {
    (7..=40).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn append(field: &mut Option<String>, value: &str) {
    let items = field.get_or_insert_with(String::new);
    if !items.is_empty() {
        items.push(',');
    }
    items.push_str(value);
}

fn recognized(key: &str, value: &str) -> bool {
    if key == "fix" {
        return matches!(value, "small" | "medium" | "large");
    }
    annotation_key(key)
}

fn annotation_key(key: &str) -> bool {
    matches!(
        key,
        "fix"
            | "PR"
            | "PR-auto"
            | "PR-closed"
            | "commit"
            | "commit-auto"
            | "commit-stale"
            | "verified"
            | "fixed"
            | "closure"
            | "renamed-from"
            | "touched"
            | "defer-cycle"
            | "reason"
            | "mute-until"
            | "suggested"
            | "decide"
            | "decided"
            | "manual"
            | "until"
            | "autofix-failed"
            | "hold"
    )
}

/// True for the name of a tag. A writer keeps these names out of descriptions,
/// because some older tools search the whole line for them.
pub fn is_tag(key: &str) -> bool {
    annotation_key(key)
}

/// Separate a description from the tags after it, in their written order.
// Only a contiguous suffix is metadata. Stop on ordinary prose instead
// of searching it for references that happen to look like annotations.
pub fn split_tags(text: &str) -> (&str, Vec<(&str, &str)>) {
    let mut rest = text.trim_ascii_end();
    let mut tags = Vec::new();
    while let Some(body) = rest.strip_suffix(')') {
        // A suggestion can describe a literal opening parenthesis. Search
        // only the current group, keeping each pass linear in its length.
        let start = body.rfind(')').map_or(0, |p| p + 1);
        let part = &body[start..];
        let Some(pos) = part.find("(suggested: ").or_else(|| part.rfind('(')) else {
            break;
        };
        let (left, group) = body.split_at(start + pos);
        let Some((key, value)) = group[1..].split_once(": ") else {
            break;
        };
        if !recognized(key, value) {
            break;
        }
        tags.push((key, value));
        rest = left.trim_ascii_end();
    }
    tags.reverse();
    (rest, tags)
}

impl<'a> Entry<'a> {
    /// Say where the problem is. Everything else about the place follows.
    pub fn set_place(&mut self, place: &'a str) {
        (self.path, self.line, self.line_end) = location(place);
        self.summary_path = summary_path(place, self.path).map(project_path);
        self.place = place;
    }

    /// Take in the tags at the end of a text and return what stands before them.
    pub fn annotations(&mut self, text: &'a str) -> &'a str {
        let (rest, tags) = split_tags(text);
        for (key, value) in tags {
            match key {
                "PR" if valid_pr(value) => append(&mut self.prs, value),
                "PR-auto" if valid_pr(value) => append(&mut self.prs_auto, value),
                "PR-closed" if valid_pr(value) => append(&mut self.prs_closed, value),
                "commit" if valid_commit(value) => append(&mut self.commits, value),
                "commit-auto" if valid_commit(value) => append(&mut self.commits_auto, value),
                "commit-stale" if valid_commit(value) => append(&mut self.commits_stale, value),
                "verified" if matches!(value, "ai" | "review") => {
                    self.verified = self.verified.or(Some(value))
                }
                "fixed" if date(value.as_bytes()) => {
                    self.fixed_date = self.fixed_date.or(Some(value))
                }
                "renamed-from" => self.renamed_from = self.renamed_from.or(nonempty(value)),
                "mute-until" if date(value.as_bytes()) => {
                    self.mute_until = self.mute_until.or(Some(value))
                }
                "fix" => self.fix_tag = self.fix_tag.or(Some(value)),
                "decide" => self.decide = self.decide.or(nonempty(value)),
                "decided" => self.decided = self.decided.or(nonempty(value)),
                "manual" => self.manual = self.manual.or(nonempty(value)),
                "until" => self.until = self.until.or(nonempty(value)),
                "autofix-failed" => self.autofix_failed = self.autofix_failed.or(nonempty(value)),
                "hold" => self.hold = self.hold.or(nonempty(value)),
                _ => (),
            }
        }
        rest
    }
}

pub fn parse(line_no: usize, raw: &str) -> Option<Entry<'_>> {
    let (status, rest) = Status::prefix(raw)?;
    let critical = rest.starts_with(" [!]");
    let header = rest.strip_prefix(" [!]").unwrap_or(rest).strip_prefix(' ');
    let prefix = header
        .and_then(|s| s.split_once(' '))
        .filter(|(d, _)| date(d.as_bytes()));
    let (date, body) = match prefix {
        Some((d, body)) => (Some(d), body),
        None => (
            raw.as_bytes()
                .windows(10)
                .position(date)
                .map(|i| &raw[i..i + 10]),
            raw,
        ),
    };
    let (place, text) = match body.strip_prefix("— ") {
        Some(text) => ("", text),
        None => body.split_once(" — ").unwrap_or((body, "")),
    };
    let (path, line, line_end) = location(if prefix.is_some() { place } else { "-" });
    // A suggestion may include parentheses. Preserve the old first-close
    // extraction even when the suffix walk leaves it in the symptom.
    let suggested = raw
        .split_once("(suggested: ")
        .and_then(|(_, s)| s.split_once(')'))
        .and_then(|(s, _)| nonempty(s));
    let mut entry = Entry {
        line_no,
        status,
        critical,
        date,
        path,
        place: if prefix.is_some() { place } else { "" },
        summary_path: summary_path(place, path).map(project_path),
        label: nonempty(place)
            .filter(|s| path.is_none() && !text.is_empty() && !s.contains(char::is_whitespace)),
        line,
        line_end,
        symptom: None,
        suggested,
        prs: None,
        prs_auto: None,
        prs_closed: None,
        commits: None,
        commits_auto: None,
        commits_stale: None,
        verified: None,
        fixed_date: None,
        renamed_from: None,
        mute_until: None,
        fix_tag: None,
        decide: None,
        decided: None,
        manual: None,
        until: None,
        autofix_failed: None,
        hold: None,
        raw,
    };
    entry.symptom = nonempty(entry.annotations(text));
    Some(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestion_and_hold_never_turn_into_confirmation() {
        let raw = r#"- [open] [!] 2026-12-21 a:01-05 — "yes" (PR-auto: a/b#3) (hold: wait)"#;
        let entry = parse(9, raw).unwrap();
        assert_eq!(entry.status, Status::Open);
        assert!(entry.critical);
        assert_eq!(entry.symptom, Some("\"yes\""));
        assert_eq!(entry.prs_auto.as_deref(), Some("a/b#3"));
        assert_eq!(entry.prs, None);
        assert_eq!(entry.hold, Some("wait"));
        assert_eq!((entry.line, entry.line_end), (Some(1), Some(5)));
    }

    #[test]
    fn ignores_unknown_status_and_prose() {
        for line in [
            "- [pending] 2026-12-21 a:3 — later",
            "  - [open] quote",
            "notes",
        ] {
            assert!(parse(1, line).is_none());
        }
    }

    #[test]
    fn only_valid_tail_references_are_actionable() {
        let entry = parse(7, "- [open] 2026-12-21 a — use (PR: a/b#3) as text (PR: #9) (commit: ZZZ0123) (PR: a/b#5)").unwrap();
        assert_eq!(entry.prs.as_deref(), Some("a/b#5"));
        assert_eq!(entry.commits, None);
        assert_eq!(entry.symptom, Some("use (PR: a/b#3) as text"));
    }

    #[test]
    fn repeated_annotations_preserve_order_and_kinds() {
        let entry = parse(3, "- [open] 2026-12-21 a — retry (PR: a/b#1) (PR-auto: c/d#2) (PR: a/b#3) (PR-closed: a/b#4)").unwrap();
        assert_eq!(entry.prs.as_deref(), Some("a/b#1,a/b#3"));
        assert_eq!(entry.prs_auto.as_deref(), Some("c/d#2"));
        assert_eq!(entry.prs_closed.as_deref(), Some("a/b#4"));
    }
}
