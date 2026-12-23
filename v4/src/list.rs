//! What the list looks like. Text goes in, text comes out, no files here.
//! Lines that nobody asked to change stay as they are, byte for byte.
use reader::ledger;
use reader::parse::{self, Entry, Status};
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::io;

/// The first lines of a new list.
pub const HEAD: &str = "# Found issues

Problems noticed along the way. The `found-issues` command writes this file.
After a merge conflict in it, run `found-issues merge`.

";

const LETTERS: &[u8] = b"bcdfghjkmnpqrstvwxyz";
const SIGNS: &[u8] = b"bcdfghjkmnpqrstvwxyz23456789";
const FULL: usize = 8;
const SHORT: usize = 4;

/// A name that stays the same when other entries come and go or tags change.
/// No vowels, so that it never spells a word.
fn name(date: &str, place: &str, text: &str) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in [date, place, text].join("\0").bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
    }
    // FNV mixes its low bits poorly. Spread them before cutting.
    hash = (hash ^ (hash >> 33)).wrapping_mul(0xff51_afd7_ed55_8ccd);
    hash ^= hash >> 33;
    (0..FULL)
        .map(|n| {
            let signs = if n == 0 { LETTERS } else { SIGNS };
            let sign = signs[(hash % signs.len() as u64) as usize];
            hash /= signs.len() as u64;
            char::from(sign)
        })
        .collect()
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
    fn new(entry: Entry<'a>) -> Self {
        let text = entry.symptom.unwrap_or_default();
        let id = name(entry.date.unwrap_or_default(), entry.place, text);
        Self { entry, id }
    }

    pub fn parse(raw: &'a str) -> Option<Self> {
        parse::parse(1, raw).map(Self::new)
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

    fn strength(&self) -> (u8, usize) {
        let status = match self.entry.status {
            Status::Fixed => 2,
            Status::Deferred => 1,
            Status::Open => 0,
        };
        (status, self.entry.raw.len())
    }
}

pub struct List<'a> {
    /// One row per name, in the order of the file.
    pub rows: Vec<Row<'a>>,
    /// Unsettled merge conflicts. Their entries are not in `rows`.
    pub conflicts: usize,
}

impl<'a> List<'a> {
    pub fn read(data: &'a str) -> Self {
        let mut rows: Vec<Row> = Vec::new();
        let mut seen = BTreeMap::new();
        let warnings = ledger::visit(data, None, |entry| {
            let row = Row::new(entry);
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
        });
        let conflicts = warnings.conflicts;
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

fn ending(data: &str) -> &'static str {
    if data.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

/// Add a line next to its relatives: after the last entry of the same file,
/// otherwise after the entry whose file comes just before it in the alphabet.
/// Two branches then rarely write at the same spot.
pub fn insert(data: &str, raw: &str) -> String {
    let eol = ending(data);
    let new = Row::parse(raw).map(|row| row.file()).unwrap_or_default();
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
    let kept = tags.iter().filter(|(key, _)| !drop.contains(key));
    kept.chain(add)
        .fold(format!("- [{status}]{head}"), |line, (key, value)| {
            format!("{line} ({key}: {value})")
        })
}

/// Text inside a tag can't contain the signs that end it.
pub fn tag_value(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    flat.replace('(', "[").replace(')', "]")
}

pub struct Settled {
    pub text: String,
    pub conflicts: usize,
    pub doubles: usize,
}

fn width(line: &str, sign: char) -> usize {
    let rest = line.trim_start_matches(sign);
    let width = line.len() - rest.len();
    let ends = rest.is_empty() || rest.starts_with(' ');
    if ends {
        width
    } else {
        0
    }
}

/// Keep what both sides wrote. The common ancestor in the middle of a diff3
/// conflict only repeats older lines.
fn join_sides(data: &str) -> io::Result<(Vec<&str>, usize)> {
    let mut out = Vec::new();
    let mut conflicts = 0;
    let mut all = lines(data).into_iter();
    while let Some(line) = all.next() {
        let size = width(bare(line), '<');
        if size < 7 {
            out.push(line);
            continue;
        }
        conflicts += 1;
        let (mut ours, mut theirs) = (Vec::new(), Vec::new());
        let mut side = Some(&mut ours);
        loop {
            let line = all.next().ok_or_else(|| {
                io::Error::other("a merge conflict has no end. Repair its markers by hand first")
            })?;
            let text = bare(line);
            if width(text, '>') == size {
                break;
            } else if width(text, '|') == size {
                side = None;
            } else if width(text, '=') == size {
                side = Some(&mut theirs);
            } else if let Some(side) = &mut side {
                side.push(line);
            }
        }
        theirs.retain(|line| !ours.iter().any(|known| bare(known) == bare(line)));
        out.append(&mut ours);
        out.append(&mut theirs);
    }
    Ok((out, conflicts))
}

/// Settle conflicts and leave one line per entry. The closed one wins.
pub fn settle(data: &str) -> io::Result<Settled> {
    unite(data, |_| true)
}

/// Leave one line for this entry. All others stay as they are.
pub fn single(data: &str, id: &str) -> io::Result<String> {
    Ok(unite(data, |other| other == id)?.text)
}

fn unite(data: &str, wanted: impl Fn(&str) -> bool) -> io::Result<Settled> {
    let (all, conflicts) = join_sides(data)?;
    let mut best: BTreeMap<String, (Reverse<(u8, usize)>, usize)> = BTreeMap::new();
    let mut names = Vec::new();
    for (at, line) in all.iter().enumerate() {
        let row = Row::parse(bare(line)).filter(|row| wanted(&row.id));
        if let Some(row) = &row {
            let rank = (Reverse(row.strength()), at);
            let first = best.entry(row.id.clone()).or_insert(rank);
            *first = rank.min(*first);
        }
        names.push(row.map(|row| row.id));
    }
    let mut text = String::new();
    let mut doubles = 0;
    let eol = ending(data);
    for (line, name) in all.iter().zip(names) {
        // The first place in the file gets the line that won.
        let line = match name {
            None => Some(*line),
            Some(name) => best.remove(&name).map(|(_, at)| all[at]),
        };
        match line {
            Some(line) => {
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push_str(eol);
                }
                text.push_str(line);
            }
            None => doubles += 1,
        }
    }
    Ok(Settled {
        text,
        conflicts,
        doubles,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "- [open] 2026-12-01 src/a.py:3 — first";
    const B: &str = "- [open] 2026-12-02 src/c.py:9 — second (fix: small)";

    fn id(raw: &str) -> String {
        Row::parse(raw).unwrap().id
    }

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
        assert!(is_id(&id(A)) && is_id(&id(A)[..4]));
        // Fixed for good. Other people's notes contain these names.
        assert_eq!(id(A), "vhtv26v2");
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
        let settled = settle(&list).unwrap();
        assert_eq!((settled.conflicts, settled.doubles), (0, 1));
        assert_eq!(settled.text, format!("{closed}\n{B}\n"));
    }

    #[test]
    fn a_conflict_keeps_the_work_of_both_sides() {
        let (a, b) = (
            mark(A, Status::Fixed, &[], &[("fixed", "2026-12-05")]),
            mark(B, Status::Fixed, &["fix"], &[("fixed", "2026-12-06")]),
        );
        let new = "- [open] 2026-12-09 src/d.py:1 — new";
        for (old, long) in [("", ""), ("||||||| base\n", ""), ("||||||| base\n", "<<")] {
            let wide = |sign: &str| sign.repeat(7 + long.len());
            let old = match old {
                "" => String::new(),
                _ => format!("{} base\n{A}\n{B}\n", wide("|")),
            };
            let list = format!(
                "# Head\n\n{} HEAD\n{a}\n{B}\n{new}\n{old}{}\n{A}\n{b}\n{} fix/b\nEnd\n",
                wide("<"),
                wide("="),
                wide(">")
            );
            assert_eq!(List::read(&list).conflicts, 1);
            let settled = settle(&list).unwrap();
            assert_eq!((settled.conflicts, settled.doubles), (1, 2));
            assert_eq!(settled.text, format!("# Head\n\n{a}\n{b}\n{new}\nEnd\n"));
        }
        let unfinished = format!("{A}\n<<<<<<< HEAD\n{B}\n=======\n");
        assert!(settle(&unfinished).is_err());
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
