//! What the list looks like. Text goes in, text comes out, no files here.
//! Lines that nobody asked to change stay as they are, byte for byte.
use crate::merge;
use crate::observe::{secret, LEFT_OUT};
use reader::parse::{self, Entry, Status};
use std::collections::BTreeMap;

/// The first lines of a new list.
pub const HEAD: &str = "# Found issues

Problems noticed along the way. The `found-issues` command writes this file.
After a merge conflict in it, run `found-issues merge`.

";

const LETTERS: &[u8] = b"bcdfghjkmnpqrstvwxyz";
const SIGNS: &[u8] = b"bcdfghjkmnpqrstvwxyz23456789";
const FULL: usize = 8;
const SHORT: usize = 4;

/// What is written before the tags. Nothing ever changes it.
fn head(raw: &str) -> Option<&str> {
    let (_, rest) = Status::prefix(raw)?;
    let head = parse::split_tags(rest).0;
    let head = match unclosed(head) {
        Some(at) => &head[..at],
        None => head,
    };
    Some(head.strip_prefix(" [!]").unwrap_or(head).trim())
}

/// Where a suggestion starts that has no end.
fn unclosed(head: &str) -> Option<usize> {
    let at = head.rfind("(suggested: ")?;
    (!head[at..].contains(')')).then_some(at)
}

/// A name that stays the same when other entries come and go or tags change.
/// No vowels, so that it never spells a word.
pub fn id(raw: &str) -> Option<String> {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in head(raw)?.bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
    }
    // FNV mixes its low bits poorly. Spread them before cutting.
    hash = (hash ^ (hash >> 33)).wrapping_mul(0xff51_afd7_ed55_8ccd);
    hash ^= hash >> 33;
    let signs = (0..FULL).map(|n| {
        let signs = if n == 0 { LETTERS } else { SIGNS };
        let sign = signs[(hash % signs.len() as u64) as usize];
        hash /= signs.len() as u64;
        char::from(sign)
    });
    Some(signs.collect())
}

pub fn is_id(word: &str) -> bool {
    (3..=FULL).contains(&word.len())
        && LETTERS.contains(&word.as_bytes()[0])
        && word.bytes().all(|b| SIGNS.contains(&b))
}

pub struct Row<'a> {
    pub entry: Entry<'a>,
    /// The whole name. `List::short` gives the one to show.
    pub id: String,
}

impl<'a> Row<'a> {
    pub fn parse(raw: &'a str) -> Option<Self> {
        Self::at(1, raw)
    }

    fn at(number: usize, raw: &'a str) -> Option<Self> {
        let mut entry = parse::parse(number, raw)?;
        let text = head(raw)?;
        let dated = entry.date.is_some_and(|date| text.starts_with(date));
        if !dated || entry.symptom.is_none() {
            by_hand(&mut entry);
        }
        let id = id(raw)?;
        Some(Self { entry, id })
    }

    pub fn tag(&self, name: &str) -> Option<&'a str> {
        let (_, rest) = Status::prefix(self.entry.raw)?;
        let mut tags = parse::split_tags(rest).1.into_iter().rev();
        tags.find(|(key, _)| *key == name).map(|(_, value)| value)
    }

    pub fn text(&self) -> &'a str {
        self.entry.symptom.unwrap_or("(no description)")
    }

    pub fn place(&self) -> &'a str {
        parse::project_path(self.entry.place)
    }

    /// The path, or the topic of an entry without one. For comparing only.
    pub fn file(&self) -> String {
        self.entry
            .summary_path
            .unwrap_or(self.entry.place)
            .to_lowercase()
    }

    /// Put aside, and the day to come back has not arrived.
    pub fn later(&self, today: &str) -> bool {
        self.entry.status == Status::Deferred
            && !self
                .entry
                .until
                .and_then(|until| until.strip_prefix("date:"))
                .is_some_and(|day| day.trim() <= today)
    }

    pub fn open(&self, today: &str) -> bool {
        self.entry.status != Status::Fixed && !self.later(today)
    }

    /// The user has to say something first.
    pub fn asks(&self) -> bool {
        self.entry.hold.is_some() || (self.entry.decide.is_some() && self.entry.decided.is_none())
    }

    /// Whether it is over as soon as its pull request is merged. Something
    /// critical, a question and what was put aside are for the user to decide,
    /// and an answer or a day that has come asks for more than that merge.
    pub fn ends_with_merge(&self) -> bool {
        let entry = &self.entry;
        entry.status == Status::Open && !entry.critical && !self.asks() && entry.decided.is_none()
    }

    fn strength(&self) -> (u8, usize) {
        let status = match self.entry.status {
            Status::Fixed => 2,
            Status::Deferred => 1,
            Status::Open => 0,
        };
        (status, self.entry.raw.len())
    }
}

/// Somebody typed this line without the date or the long dash. Find out what they meant.
fn by_hand(entry: &mut Entry) {
    let Some((_, rest)) = Status::prefix(entry.raw) else {
        return;
    };
    let text = entry.annotations(rest);
    let text = text.strip_prefix(" [!]").unwrap_or(text).trim();
    let text = match text.split_once(' ') {
        Some((first, text)) if Some(first) == entry.date => text,
        // Another date in the line, for example the day of the fix.
        _ => {
            entry.date = None;
            text
        }
    };
    let text = text.trim_start_matches(['—', '-', ' ']);
    let (place, text) = [" — ", " – ", " -- ", " - ", ": "]
        .iter()
        .filter_map(|dash| text.split_once(dash))
        .find(|(place, _)| !place.contains(' '))
        .unwrap_or(("", text));
    entry.set_place(place);
    entry.symptom = Some(text).filter(|text| !text.is_empty());
}

pub struct List<'a> {
    /// One row per name, in the order of the file.
    pub rows: Vec<Row<'a>>,
    /// Unsettled merge conflicts. Their entries are not in `rows`.
    pub conflicts: usize,
}

impl<'a> List<'a> {
    pub fn read(data: &'a str) -> Self {
        let (conflicts, inside) = merge::inside(data);
        let mut rows: Vec<Row> = Vec::new();
        let mut seen = BTreeMap::new();
        for (at, line) in data.lines().enumerate() {
            // Neither side of a conflict is the truth.
            let Some(row) = Row::at(at + 1, line).filter(|_| !inside[at]) else {
                continue;
            };
            match seen.get(&row.id) {
                Some(&at) => {
                    let known: &mut Row = &mut rows[at];
                    if row.strength() > known.strength() {
                        *known = row;
                    }
                }
                None => {
                    seen.insert(row.id.clone(), rows.len());
                    rows.push(row);
                }
            }
        }
        Self { rows, conflicts }
    }

    /// As short as possible without meaning two entries that aren't closed.
    pub fn short(&self, row: &Row) -> String {
        let others = self
            .rows
            .iter()
            .filter(|other| other.id != row.id && other.entry.status != Status::Fixed);
        let same = |other: &Row| {
            let pairs = other.id.bytes().zip(row.id.bytes());
            pairs.take_while(|(a, b)| a == b).count()
        };
        let length = others.map(same).max().map_or(0, |n| n + 1);
        row.id[..length.clamp(SHORT, FULL)].to_owned()
    }
}

/// The lines with their endings, and where conflicts are.
fn lines(data: &str) -> Vec<&str> {
    data.split_inclusive('\n').collect()
}

fn bare(line: &str) -> &str {
    line.trim_end_matches(['\r', '\n'])
}

pub fn ending(data: &str) -> &'static str {
    if data.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

/// Add a line next to its relatives: after the last entry of the same file,
/// otherwise after the entry whose file comes just before it in the alphabet.
/// Two branches then rarely write at the same spot. Lines below it can come along.
pub fn insert(data: &str, raw: &str) -> String {
    let eol = ending(data);
    let first = raw.lines().next().unwrap_or_default();
    let new = Row::parse(first).map(|row| row.file()).unwrap_or_default();
    let all = lines(data);
    let entries: Vec<_> = all
        .iter()
        .enumerate()
        .filter_map(|(at, line)| Some((Row::parse(bare(line))?.file(), at)))
        .collect();
    let before = entries.iter().filter(|(file, _)| *file <= new).max();
    let at = match (before, entries.first()) {
        // Indented lines belong to the entry above them.
        (Some((_, at)), _) => {
            let more = all[at + 1..]
                .iter()
                .take_while(|line| line.starts_with([' ', '\t']) && !line.trim().is_empty());
            at + 1 + more.count()
        }
        (None, Some((_, first))) => *first,
        (None, None) => all.len(),
    };
    let (mut head, tail) = (all[..at].concat(), all[at..].concat());
    if !head.is_empty() && !head.ends_with('\n') {
        head.push_str(eol);
    }
    format!("{head}{raw}{eol}{tail}")
}

/// Swap one line. The number counts from one, as in `Entry::line_no`.
pub fn replace(data: &str, number: usize, raw: &str) -> String {
    let mut all = lines(data);
    let old = all[number - 1];
    let new = format!("{raw}{}", &old[bare(old).len()..]);
    all[number - 1] = &new;
    all.concat()
}

/// A line with another status, without some tags and with new ones at the end.
pub fn mark(raw: &str, status: Status, drop: &[&str], add: &[(&str, &str)]) -> String {
    let (_, rest) = Status::prefix(raw).expect("an entry");
    let (head, tags) = parse::split_tags(rest);
    let status = match status {
        Status::Open => "open",
        Status::Deferred => "deferred",
        Status::Fixed => "fixed",
    };
    // "(fixed: never)" is part of a sentence.
    let real = |key, value| match key {
        "fixed" => is_date(value),
        "verified" => matches!(value, "ai" | "review"),
        _ => true,
    };
    let kept = tags
        .iter()
        .filter(|(key, value)| !drop.contains(key) || !real(*key, value));
    let end = if unclosed(head).is_some() { ")" } else { "" };
    kept.chain(add)
        .fold(format!("- [{status}]{head}{end}"), |line, (key, value)| {
            format!("{line} ({key}: {value})")
        })
}

pub fn is_date(word: &str) -> bool {
    word.len() == 10
        && word.bytes().enumerate().all(|(at, b)| match at {
            4 | 7 => b == b'-',
            _ => b.is_ascii_digit(),
        })
}

/// Text inside a tag can't contain the signs that end it. The list goes out with
/// the project, so a key doesn't belong there.
pub fn tag_value(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let flat = if secret(&flat) { LEFT_OUT } else { &flat };
    flat.replace('(', "[").replace(')', "]")
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "- [open] 2026-12-01 src/a.py:3 — first";
    const B: &str = "- [open] 2026-12-02 src/c.py:9 — second (fix: small)";

    #[test]
    fn a_name_survives_closing_and_tags_and_never_looks_like_a_word() {
        let closed = mark(
            A,
            Status::Fixed,
            &[],
            &[("verified", "ai"), ("fixed", "2026-12-05")],
        );
        assert_eq!(
            closed,
            "- [fixed] 2026-12-01 src/a.py:3 — first (verified: ai) (fixed: 2026-12-05)"
        );
        assert_eq!(id(A), id(&closed));
        assert_eq!(id(A), id(&A.replace("[open]", "[open] [!]")));
        assert_ne!(id(A), id(&A.replace("12-01", "12-02")));
        let name = id(A).unwrap();
        assert!(is_id(&name) && is_id(&name[..4]));
        // Fixed for good. Other people's notes contain these names.
        assert_eq!(id(A).unwrap(), "zhjzr4z3");
        for word in ["it", "done", "3fk", "k3", "k3f!", "duplicate"] {
            assert!(!is_id(word), "{word}");
        }
    }

    #[test]
    fn a_new_entry_goes_next_to_its_file() {
        let list = format!("# Head\n\n{A}\n  more about it\n{B}\n\nThe end\n");
        let same = "- [open] 2026-12-09 src/A.py:1 — new";
        let between = "- [open] 2026-12-09 src/b.py — new";
        let first = "- [open] 2026-12-09 README.md:2 — new";
        let expected = |raw: &str, at: usize| {
            let mut all: Vec<_> = list.lines().collect();
            all.insert(at, raw);
            all.join("\n") + "\n"
        };
        assert_eq!(insert(&list, same), expected(same, 4));
        assert_eq!(insert(&list, between), expected(between, 4));
        assert_eq!(insert(&list, first), expected(first, 2));
        let topic = "- [open] 2026-12-09 welcome email — new";
        assert_eq!(insert(&list, topic), expected(topic, 5));
        assert_eq!(insert("", A), format!("{A}\n"));
        assert_eq!(insert("# Head", A), format!("# Head\n{A}\n"));
    }

    #[test]
    fn windows_line_ends_and_unknown_lines_stay() {
        let list = format!("# Head\r\n- [ ] a task\r\n{A}\r\n- [wontfix] old\r\n{B}");
        let new = "- [open] 2026-12-09 src/z.py:1 — new";
        assert_eq!(insert(&list, new), format!("{list}\r\n{new}\r\n"));
        let entry = &List::read(&list).rows[0].entry;
        let closed = mark(A, Status::Fixed, &[], &[]);
        assert_eq!(
            replace(&list, entry.line_no, &closed),
            list.replace("[open] 2026-12-01", "[fixed] 2026-12-01")
        );
    }

    #[test]
    fn tags_come_and_go_without_touching_the_text() {
        let raw = "- [open] 2026-12-01 a.py:3 — see (this) (suggested: use f( here) (hold: wait) (PR: a/b#1)";
        assert_eq!(
            mark(raw, Status::Open, &["hold"], &[("decide", &tag_value("A (or\n B)?"))]),
            "- [open] 2026-12-01 a.py:3 — see (this) (suggested: use f( here) (PR: a/b#1) (decide: A [or B]?)"
        );
    }

    #[test]
    fn the_same_entry_twice_counts_once_and_the_closed_one_wins() {
        let closed = mark(A, Status::Fixed, &[], &[("fixed", "2026-12-05")]);
        let list = format!("{A}\n{B}\n{closed}\n");
        let read = List::read(&list);
        assert_eq!(read.rows.len(), 2);
        assert_eq!(read.rows[0].entry.status, Status::Fixed);
        assert_eq!(read.rows[0].entry.line_no, 3);
    }

    #[test]
    fn lines_that_somebody_typed_are_understood() {
        for (line, place, text) in [
            (
                "2026-12-01 src/a.py:3 - broken loop",
                "src/a.py:3",
                "broken loop",
            ),
            ("[!] 2026-12-01 src/a.py:3: broken", "src/a.py:3", "broken"),
            ("src/a.py:3 — missing check", "src/a.py:3", "missing check"),
            ("the button is grey", "", "the button is grey"),
            ("2026-12-01", "", "2026-12-01"),
        ] {
            let raw = format!("- [open] {line} (decide: why? [or not])");
            let row = Row::parse(&raw).unwrap();
            assert_eq!((row.place(), row.text()), (place, text), "{raw}");
            assert!(row.asks(), "{raw}");
        }
    }

    #[test]
    fn no_change_to_an_entry_ever_changes_its_name() {
        let starts = ["", " [!]"];
        let heads = [
            " 2026-12-01 src/a.py:3 — first",
            " 2026-12-01 src/a.py:3 - first",
            " src/a.py:3 — first",
            " src/b.py:3 — first",
            " first",
            " 2026-12-01 a — see (this) and (that",
            " 2026-12-01 a — shown (on 2026-12-02)",
        ];
        let tags = [
            "",
            " (suggested: use f(x) now)",
            " (suggested: use foo",
            " (suggested: use foo (fix: small)",
            " (fixed: yes)",
            " (decide: a?) (PR: a/b#1)",
            " (hold: x) and more",
            ") (reason: y)",
        ];
        let mut names = std::collections::BTreeSet::new();
        for (head, tags) in heads.iter().flat_map(|h| tags.iter().map(move |t| (h, t))) {
            let raw = |start| format!("- [open]{start}{head}{tags}");
            let own = id(&raw(starts[0])).unwrap();
            assert_eq!(own, id(&raw(starts[1])).unwrap());
            let mut line = raw(starts[1]);
            for (status, drop, add) in [
                (Status::Open, vec!["decide"], vec![("decided", "yes")]),
                (Status::Deferred, vec![], vec![("until", "date:2027-01-01")]),
                (
                    Status::Fixed,
                    vec!["until"],
                    vec![("closure", "gone"), ("fixed", "2026-12-05")],
                ),
                (Status::Open, vec!["fixed", "closure"], vec![]),
            ] {
                line = mark(&line, status, &drop, &add);
                assert_eq!(id(&line).as_ref(), Some(&own), "{line}");
            }
            names.insert(own);
        }
        assert!(names.len() >= heads.len() * 3, "{}", names.len());
    }

    #[test]
    fn a_name_gets_longer_only_when_it_has_to() {
        let mut list = String::new();
        for n in 0..3000 {
            list += &format!("- [open] 2026-12-01 src/a.py:{n} — problem {n}\n");
        }
        let list = List::read(&list);
        assert_eq!(list.rows.len(), 3000);
        let mut short: Vec<_> = list.rows.iter().map(|row| list.short(row)).collect();
        for (row, short) in list.rows.iter().zip(&short) {
            let same = list
                .rows
                .iter()
                .filter(|other| other.id.starts_with(short.as_str()));
            assert_eq!(same.count(), 1, "{short} for {}", row.id);
        }
        assert!(short.iter().filter(|s| s.len() > SHORT).count() < 60);
        short.sort_unstable();
        short.dedup();
        assert_eq!(short.len(), 3000);
    }

    #[test]
    fn put_aside_until_a_day_comes_back_by_itself() {
        let raw = mark(A, Status::Deferred, &[], &[("until", "date:2027-01-15")]);
        let row = Row::parse(&raw).unwrap();
        assert!(row.later("2027-01-14") && !row.open("2027-01-14"));
        assert!(row.open("2027-01-15"));
        let raw = mark(A, Status::Deferred, &[], &[("reason", "not now")]);
        assert!(Row::parse(&raw).unwrap().later("2099-01-01"));
    }
}
