//! Bring two versions of the list together, entry by entry. The side that
//! changed an entry wins, and a closed entry stays closed.
use crate::list::{ending, insert, mark, Row};
use reader::parse::{split_tags, Status};
use std::collections::{BTreeMap, BTreeSet};

/// These tags can be there more than once.
const SEVERAL: [&str; 8] = [
    "PR",
    "PR-auto",
    "PR-closed",
    "commit",
    "commit-auto",
    "commit-stale",
    "suggested",
    "renamed-from",
];

fn width(line: &str, sign: char) -> usize {
    let rest = line.trim_start_matches(sign);
    let width = line.len() - rest.len();
    let ends = rest.is_empty() || rest.starts_with(' ');
    if ends && width >= 3 {
        width
    } else {
        0
    }
}

fn bare(line: &str) -> &str {
    line.trim_end_matches(['\r', '\n'])
}

/// Where a conflict is, in line numbers from zero. A project can choose
/// shorter or longer markers, so only a complete set counts.
struct Conflict {
    start: usize,
    old: Option<usize>,
    middle: usize,
    end: usize,
}

/// One look at each line, however many markers there are and however long.
fn conflicts(lines: &[&str]) -> Vec<Conflict> {
    // For each width: where one has begun, and its other markers so far.
    let mut begun: BTreeMap<usize, (usize, Option<usize>, Option<usize>)> = BTreeMap::new();
    let mut found = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let line = bare(line);
        let Some(sign) = line.chars().next().filter(|sign| "<|=>".contains(*sign)) else {
            continue;
        };
        let size = width(line, sign);
        if size == 0 {
            continue;
        }
        if sign == '<' {
            // An earlier one without an end was a leftover.
            begun.insert(size, (at, None, None));
            continue;
        }
        let Some((start, old, middle)) = begun.get_mut(&size) else {
            continue;
        };
        match (sign, *middle) {
            ('|', None) => *old = old.or(Some(at)),
            ('=', None) => *middle = Some(at),
            ('>', Some(middle)) => {
                found.push(Conflict {
                    start: *start,
                    old: *old,
                    middle,
                    end: at,
                });
                begun.remove(&size);
            }
            _ => (),
        }
    }
    // Inside of a conflict, other markers are only text.
    found.sort_by_key(|conflict| conflict.start);
    let mut last = None;
    found.retain(|conflict| {
        let free = last.is_none_or(|last| conflict.start > last);
        if free {
            last = Some(conflict.end);
        }
        free
    });
    found
}

/// The number of conflicts, and for each line whether it belongs to one.
pub fn inside(data: &str) -> (usize, Vec<bool>) {
    let lines: Vec<_> = data.lines().collect();
    let found = conflicts(&lines);
    let mut inside = vec![false; lines.len()];
    for conflict in &found {
        inside[conflict.start..=conflict.end].fill(true);
    }
    (found.len(), inside)
}

/// The number of a line that Git left behind and that belongs to nothing.
pub fn leftover(data: &str) -> Option<usize> {
    let mut lines = data.lines();
    let at = lines.position(|line| ['<', '|', '>'].iter().any(|sign| width(line, *sign) >= 7));
    at.map(|at| at + 1)
}

/// An entry with the indented lines below it, or any other line.
struct Part<'a> {
    id: Option<String>,
    line: String,
    notes: Vec<&'a str>,
}

impl<'a> Part<'a> {
    fn same(&self, other: &Self) -> bool {
        let all = |part: &Self| {
            let lines = std::iter::once(&*part.line).chain(part.notes.iter().copied());
            lines.map(|line| bare(line).to_owned()).collect::<Vec<_>>()
        };
        all(self) == all(other)
    }

    /// Take in what happened to the same entry elsewhere.
    fn join(&mut self, old: Option<&Self>, other: &Self) {
        self.line = one_line(old.map(|old| &*old.line), &self.line, &other.line);
        let known = |notes: &[&str], note: &str| notes.iter().any(|n| bare(n) == bare(note));
        if let Some(old) = old {
            self.notes
                .retain(|note| !known(&old.notes, note) || known(&other.notes, note));
        }
        for note in &other.notes {
            if !known(&self.notes, note) && !old.is_some_and(|old| known(&old.notes, note)) {
                self.notes.push(note);
            }
        }
    }
}

/// The parts of a list. The same entry twice becomes one, at its first place.
fn parts(data: &str, wanted: impl Fn(&str) -> bool) -> (Vec<Part<'_>>, usize) {
    let mut all: Vec<Part> = Vec::new();
    let mut seen = BTreeMap::new();
    let mut last = None;
    let mut doubles = 0;
    for line in data.split_inclusive('\n') {
        let indented = line.starts_with([' ', '\t']) && !line.trim().is_empty();
        if let (true, Some(at)) = (indented, last) {
            let entry: &mut Part = &mut all[at];
            if !entry.notes.iter().any(|note| bare(note) == bare(line)) {
                entry.notes.push(line);
            }
            continue;
        }
        let id = Row::parse(bare(line)).map(|row| row.id);
        let part = Part {
            id: id.clone(),
            line: line.to_owned(),
            notes: Vec::new(),
        };
        last = match id.filter(|id| wanted(id)) {
            None => part.id.is_some().then_some(all.len()),
            Some(id) => match seen.get(&id).copied() {
                Some(at) => {
                    doubles += 1;
                    let first: &mut Part = &mut all[at];
                    first.join(None, &part);
                    last = Some(at);
                    continue;
                }
                None => {
                    seen.insert(id, all.len());
                    Some(all.len())
                }
            },
        };
        all.push(part);
    }
    (all, doubles)
}

fn text(parts: &[Part], eol: &str) -> String {
    let mut out = String::new();
    let lines = parts
        .iter()
        .flat_map(|part| std::iter::once(&*part.line).chain(part.notes.iter().copied()));
    for line in lines {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push_str(eol);
        }
        out.push_str(line);
    }
    out
}

/// Two versions of one entry. Without the older version it isn't known who
/// changed something, so everything stays.
fn one_line(old: Option<&str>, ours: &str, theirs: &str) -> String {
    let (raw, end) = ours.split_at(bare(ours).len());
    let (a, b) = (raw, bare(theirs));
    let old = old.map(bare);
    if a == b || old == Some(b) {
        return ours.to_owned();
    }
    if old == Some(a) {
        return format!("{b}{end}");
    }
    let read = |line| {
        let (status, rest) = Status::prefix(line).unwrap_or((Status::Open, ""));
        (status, split_tags(rest).1)
    };
    let ((mine, tags), (other, more)) = (read(a), read(b));
    let (was, before) = old.map(read).unzip();
    let before = before.unwrap_or_default();
    let status = match (mine, other) {
        (Status::Fixed, _) | (_, Status::Fixed) => Status::Fixed,
        _ if mine == other || was == Some(other) => mine,
        _ if was == Some(mine) => other,
        _ => Status::Deferred,
    };
    let mut kept: Vec<_> = tags.clone();
    kept.retain(|tag| !before.contains(tag) || more.contains(tag));
    for tag in &more {
        let taken = !SEVERAL.contains(&tag.0) && kept.iter().any(|(key, _)| *key == tag.0);
        if !taken && !kept.contains(tag) && !before.contains(tag) {
            kept.push(*tag);
        }
    }
    let drop: Vec<_> = tags.iter().map(|(key, _)| *key).collect();
    // One side can have marked it as critical.
    let head = if b.contains("] [!] ") { b } else { a };
    let drop = [drop, more.iter().map(|(key, _)| *key).collect()].concat();
    mark(head, status, &drop, &kept) + end
}

/// What both sides wrote since `old`. A line that one side removed stays away
/// unless the other side changed it.
pub fn combine(old: Option<&str>, ours: &str, theirs: &str) -> String {
    let all = |_: &str| true;
    let (mut mine, _) = parts(ours, all);
    let (other, _) = parts(theirs, all);
    let (before, _) = parts(old.unwrap_or_default(), all);
    fn index<'p, 'a>(parts: &'p [Part<'a>]) -> BTreeMap<&'p str, &'p Part<'a>> {
        let entries = parts.iter().filter_map(|p| Some((p.id.as_deref()?, p)));
        entries.collect()
    }
    let (their, was) = (index(&other), index(&before));
    mine.retain_mut(|part| {
        let Some(id) = part.id.clone() else {
            return true;
        };
        let old = was.get(&*id).copied();
        match their.get(&*id) {
            Some(new) => {
                if !part.same(new) {
                    part.join(old, new);
                }
                true
            }
            None => !old.is_some_and(|old| old.same(part)),
        }
    });
    let known: BTreeSet<_> = mine.iter().filter_map(|part| part.id.clone()).collect();
    let eol = ending(ours);
    let prose: BTreeSet<_> = [ours, old.unwrap_or_default()]
        .iter()
        .flat_map(|text| text.lines())
        .collect();
    let mut out = text(&mine, eol);
    for part in &other {
        let block = text(std::slice::from_ref(part), eol);
        let block = bare(&block).replace("\r\n", "\n").replace('\n', eol);
        match &part.id {
            Some(id) => {
                let gone = was.get(&**id).is_some_and(|old| old.same(part));
                if !known.contains(id) && !gone {
                    out = insert(&out, &block);
                }
            }
            None if block.trim().is_empty() || prose.contains(&*block) => (),
            None => {
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push_str(eol);
                }
                out += &format!("{block}{eol}");
            }
        }
    }
    out
}

/// What somebody typed into a list that Git could not merge: everything that
/// is in none of the versions Git knows. `now` is the result so far.
pub fn typed(data: &str, known: &[&str], now: &str) -> String {
    let lines: Vec<_> = data.split_inclusive('\n').collect();
    let mut markers = BTreeSet::new();
    for conflict in conflicts(&lines) {
        markers.extend([conflict.start, conflict.middle, conflict.end]);
        markers.extend(conflict.old);
    }
    let lines = lines.iter().enumerate();
    let text: String = lines
        .filter(|(at, _)| !markers.contains(at))
        .map(|(_, line)| *line)
        .collect();
    let known: BTreeSet<_> = known.iter().flat_map(|text| text.lines()).collect();
    let (now, _) = parts(now, |_| true);
    let mut new = parts(&text, |_| false).0;
    new.retain_mut(|part| {
        if !known.contains(bare(&part.line)) {
            return true;
        }
        // Only a note below it is new. The entry itself is up to date.
        part.notes.retain(|note| !known.contains(bare(note)));
        if let Some(entry) = now.iter().find(|entry| entry.id == part.id) {
            part.line.clone_from(&entry.line);
        }
        part.id.is_some() && !part.notes.is_empty()
    });
    self::text(&new, ending(data))
}

pub struct Settled {
    pub text: String,
    pub conflicts: usize,
    pub doubles: usize,
}

/// Settle the conflicts that stand in the text, and leave one line per entry.
pub fn settle(data: &str) -> Settled {
    let lines: Vec<_> = data.split_inclusive('\n').collect();
    let found = conflicts(&lines);
    let text = if found.is_empty() {
        data.to_owned()
    } else {
        // Each version is what stands around the conflicts plus its own part.
        let version = |part: &dyn Fn(&Conflict) -> std::ops::Range<usize>| {
            let mut out = String::new();
            let mut from = 0;
            for conflict in &found {
                out += &lines[from..conflict.start].concat();
                out += &lines[part(conflict)].concat();
                from = conflict.end + 1;
            }
            out + &lines[from..].concat()
        };
        let ours = version(&|c| c.start + 1..c.old.unwrap_or(c.middle));
        let theirs = version(&|c| c.middle + 1..c.end);
        let known = found.iter().all(|c| c.old.is_some());
        let old = known.then(|| version(&|c| c.old.map_or(0, |old| old + 1)..c.middle));
        combine(old.as_deref(), &ours, &theirs)
    };
    let (all, doubles) = parts(&text, |_| true);
    Settled {
        text: self::text(&all, ending(data)),
        conflicts: found.len(),
        doubles,
    }
}

/// Leave one line for this entry. All others stay as they are.
pub fn single(data: &str, id: &str) -> String {
    text(&parts(data, |other| other == id).0, ending(data))
}

/// The list without this entry and its notes.
pub fn without(data: &str, id: &str) -> String {
    let (mut all, _) = parts(data, |other| other == id);
    all.retain(|part| part.id.as_deref() != Some(id));
    text(&all, ending(data))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "# Head\n\n";
    const A: &str = "- [open] 2026-12-01 src/a.py:3 — first";
    const B: &str = "- [open] 2026-12-02 src/c.py:9 — second (fix: small)";

    fn closed(raw: &str, day: &str) -> String {
        let tags = [("verified", "ai"), ("fixed", day)];
        mark(raw, Status::Fixed, &["decide", "hold"], &tags)
    }

    fn list(lines: &[&str]) -> String {
        format!("{HEAD}{}\n", lines.join("\n"))
    }

    fn three(old: &str, ours: &str, theirs: &str) -> String {
        let one = combine(
            Some(&list(&[old, B])),
            &list(&[ours, B]),
            &list(&[theirs, B]),
        );
        let mut lines = one.strip_prefix(HEAD).unwrap().lines();
        let line = lines.next().unwrap().to_owned();
        assert_eq!((lines.next(), lines.next()), (Some(B), None));
        line
    }

    #[test]
    fn the_side_that_changed_an_entry_wins() {
        let asks = mark(
            A,
            Status::Open,
            &[],
            &[("decide", "red or blue, and why not green?")],
        );
        let answered = mark(&asks, Status::Open, &["decide"], &[("decided", "red")]);
        assert_eq!(three(&asks, &asks, &answered), answered);
        assert_eq!(three(&asks, &answered, &asks), answered);
        let later = mark(A, Status::Deferred, &[], &[("reason", "not now")]);
        assert_eq!(three(&later, A, &later), A);
        assert_eq!(three(A, A, &later), later);
        // Both changed it.
        assert_eq!(
            three(&asks, &answered, &closed(&asks, "2026-12-05")),
            "- [fixed] 2026-12-01 src/a.py:3 — first (decided: red) (verified: ai) (fixed: 2026-12-05)"
        );
        let two = closed(A, "2026-12-06");
        assert_eq!(
            three(A, &closed(A, "2026-12-05"), &two),
            closed(A, "2026-12-05")
        );
        assert_eq!(three(&two, A, &two), A);
    }

    #[test]
    fn nothing_gets_lost_when_the_older_version_is_unknown() {
        let with = |value| mark(A, Status::Open, &[], &[("suggested", value)]);
        let both = combine(None, &list(&[&with("one"), B]), &list(&[&with("two")]));
        assert_eq!(
            both,
            list(&[&format!("{A} (suggested: one) (suggested: two)"), B])
        );
    }

    #[test]
    fn removed_entries_stay_away_and_notes_stay_with_their_entry() {
        let note = "  seen in the nightly run";
        let new = "- [open] 2026-12-09 src/d.py:1 — new";
        let (ours, theirs) = (list(&[A, note, B]), list(&[A, B, new, note]));
        assert_eq!(
            combine(Some(&list(&[A, B])), &ours, &theirs),
            list(&[A, note, B, new, note])
        );
        // One side moved a closed entry to the archive.
        let old = closed(A, "2026-12-05");
        let before = list(&[&old, B]);
        assert_eq!(combine(Some(&before), &list(&[B]), &before), list(&[B]));
        assert_eq!(combine(Some(&before), &before, &list(&[B])), list(&[B]));
        assert_eq!(
            combine(Some(&before), &list(&[B]), &list(&[A, B])),
            list(&[A, B])
        );
        // A sentence of the other side.
        let said = format!("{}Ask Ann.\n", list(&[A]));
        assert_eq!(
            combine(Some(&list(&[A])), &list(&[A, B]), &said),
            format!("{}Ask Ann.\n", list(&[A, B]))
        );
    }

    #[test]
    fn a_conflict_keeps_the_work_of_both_sides() {
        let (a, b) = (closed(A, "2026-12-05"), closed(B, "2026-12-06"));
        let new = "- [open] 2026-12-09 src/d.py:1 — new";
        for (diff3, size) in [(false, 7), (true, 7), (true, 9), (false, 5)] {
            let wide = |sign: &str| sign.repeat(size);
            let old = match diff3 {
                false => String::new(),
                true => format!("{} base\n{A}\n{B}\n", wide("|")),
            };
            let data = format!(
                "{HEAD}{} HEAD\n{a}\n{B}\n{new}\n{old}{}\n{A}\n{b}\n{} fix/b\nEnd\n",
                wide("<"),
                wide("="),
                wide(">")
            );
            assert_eq!(inside(&data).0, 1);
            let done = settle(&data);
            assert_eq!(done.conflicts, 1);
            assert_eq!(done.text, format!("{}End\n", list(&[&a, &b, new])));
            assert_eq!(leftover(&done.text), None);
        }
    }

    #[test]
    fn what_somebody_typed_into_a_conflict_is_found() {
        let new = "- [open] 2026-12-09 src/d.py:1 — typed";
        let answered = format!("{A} (decided: red)");
        let asks = format!("{A} (decide: red?)");
        let base = list(&[&asks, B]);
        let data = list(&[
            &answered,
            new,
            "<<<<<<< HEAD",
            B,
            "  a note",
            "=======",
            B,
            ">>>>>>> x",
        ]);
        assert_eq!(
            typed(&data, &[&base], &base),
            format!("{answered}\n{new}\n{B}\n  a note\n")
        );
        assert_eq!(typed(&base, &[&base], &base), "");
    }

    #[test]
    fn only_a_complete_conflict_counts() {
        for line in [
            "< 5 open is the goal",
            "<<<<<<< HEAD",
            ">>>>>>> x",
            "=======",
            "> quote",
        ] {
            let data = format!("{A}\n{line}\n{B}\n");
            assert_eq!(inside(&data).0, 0, "{line}");
            assert_eq!(settle(&data).text, data);
            let left = line.starts_with(">>>") || line.starts_with("<<<");
            assert_eq!(leftover(&data), left.then_some(2), "{line}");
        }
    }

    #[test]
    fn many_markers_take_no_longer_than_other_lines() {
        let lines: Vec<_> = (7..3000).map(|size| "<".repeat(size)).collect();
        let start = std::time::Instant::now();
        assert_eq!(inside(&lines.join("\n")).0, 0);
        assert!(start.elapsed() < std::time::Duration::from_secs(2));
    }

    #[test]
    fn a_conflict_inside_of_another_is_text() {
        let long = "<<<<<<<<<\n=========\n>>>>>>>>>\n";
        let short = "<<<<<<<\n=======\n";
        let data = format!("<<<<<<<<<\n{short}=========\n>>>>>>>\n>>>>>>>>>\nEnd\n{long}");
        let (count, inside) = inside(&data);
        assert_eq!(count, 2);
        assert_eq!(inside.iter().position(|inside| !inside), Some(6));
    }

    #[test]
    fn the_same_entry_twice_becomes_one() {
        let done = closed(A, "2026-12-05");
        let data = format!("{A}\r\n  a note\r\n{B}\r\n{done}\r\n  a note\r\n  one more");
        let settled = settle(&data);
        assert_eq!(settled.doubles, 1);
        assert_eq!(
            settled.text,
            format!("{done}\r\n  a note\r\n  one more\r\n{B}\r\n")
        );
        let id = Row::parse(B).unwrap().id;
        assert_eq!(single(&data, &id), data);
    }
}
