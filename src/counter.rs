//! The status line: what is open, what waits for the user, what a fix is doing.
//! It is drawn all the time, so it never complains and never waits for a server.
use crate::commands::{clean, today};
use crate::list::{List, Row};
use crate::project::{slashes, Project};
use crate::pulls::{self, Now, Pulls};
use crate::settings::Settings;
use crate::work::{self, Stage, Work};
use crate::{fix, invalid, store, turn};
use reader::parse::Status;
use serde_json::Value;
use std::env;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

const DIM: &str = "2";
const RED: &str = "31";
const BOLD_RED: &str = "1;31";
const GREEN: &str = "32";
const YELLOW: &str = "33";
const VIOLET: &str = "1;35";
const BLUE: &str = "36";
/// Between other things in a line that somebody else draws.
const NARROW: usize = 72;
/// How much there is room for, if nobody says it.
const USUAL: usize = 100;
/// Pull requests of one kind. Nobody reads a longer row of numbers.
const NUMBERS: usize = 3;

#[derive(Clone, Copy, PartialEq)]
enum Format {
    /// A piece for a line with other things in it, as version 3 had it.
    Segment,
    /// The same without colours.
    Plain,
    /// A whole line of its own.
    Row,
}

/// Words of one colour, and what a click on them opens.
struct Piece {
    text: String,
    color: &'static str,
    link: Option<String>,
}

type Part = Vec<Piece>;

fn piece(text: impl Into<String>, color: &'static str) -> Piece {
    let text = text.into();
    Piece {
        text,
        color,
        link: None,
    }
}

impl Piece {
    fn to(mut self, link: &str) -> Self {
        self.link = Some(link.to_owned());
        self
    }

    fn draw(&self, format: Format) -> String {
        let plain = |link: &&String| link.bytes().all(|byte| byte.is_ascii_graphic());
        let link = self.link.as_ref().filter(plain);
        let link = link.filter(|_| format == Format::Row);
        let mut codes = vec![self.color];
        codes.extend(link.map(|_| "4"));
        codes.retain(|code| !code.is_empty());
        let text = match format == Format::Plain || codes.is_empty() {
            true => self.text.clone(),
            false => format!("\x1b[{}m{}\x1b[0m", codes.join(";"), self.text),
        };
        link.map_or(text.clone(), |link| {
            format!("\x1b]8;;{link}\x07{text}\x1b]8;;\x07")
        })
    }
}

/// How many columns it takes. Letters of some languages take two.
fn width(parts: &[Part]) -> usize {
    let one = |c: char| {
        if c < '\u{1100}' || ('\u{2000}'..'\u{2e80}').contains(&c) {
            1
        } else {
            2
        }
    };
    let text = |part: &Part| -> usize { part.iter().flat_map(|it| it.text.chars()).map(one).sum() };
    parts.iter().map(text).sum::<usize>() + 3 * parts.len().saturating_sub(1)
}

fn many(count: usize, one: &str, more: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { more })
}

/// The start of a description, for a glance.
fn short(text: &str, limit: usize) -> String {
    let text = clean(text).replace('`', "");
    let Some((end, _)) = text.char_indices().nth(limit) else {
        return text;
    };
    // A whole word looks better, if that doesn't take too much away.
    let start = &text[..end];
    let words = start.rfind(' ').filter(|at| *at > end / 2);
    format!("{}…", start[..words.unwrap_or(end)].trim_end())
}

/// A browser or an editor opens it.
fn address(path: &Path) -> String {
    let path = slashes(path);
    let mut out = String::from(if path.starts_with('/') {
        "file://"
    } else {
        "file:///"
    });
    for byte in path.bytes() {
        match byte.is_ascii_alphanumeric() || b"/:._-~".contains(&byte) {
            true => out.push(byte.into()),
            false => out += &format!("%{byte:02X}"),
        }
    }
    out
}

struct Counter {
    open: usize,
    critical: usize,
    questions: usize,
    today: usize,
    waiting: usize,
    running: Vec<Work>,
    /// What our pull requests wait for, sorted by that.
    pulls: Vec<(Now, String)>,
    list: String,
}

impl Counter {
    fn read(project: &Project) -> io::Result<Self> {
        let data = store::read(&project.list)?;
        let list = List::read(&data);
        let today = today();
        // This also forgets the fixes that are over.
        fix::states(project, &list);
        let all = work::all(project);
        pulls::ask_soon(project, &list, &all);
        let pulls = Pulls::load(project);
        let merged = |work: &&Work| {
            let known = |url: &String| pulls.now(url) == Now::Merged;
            work.stage == Stage::Shipped
                && (work.merged.is_some() || work.url.as_ref().is_some_and(known))
        };
        let arrived: Vec<_> = all
            .iter()
            .filter(merged)
            .flat_map(|work| &work.ids)
            .collect();
        let solved = |row: &Row| {
            let ends = || row.ends_with_merge(&today) && pulls.arrived(row).is_some();
            arrived.contains(&&row.id) || ends()
        };
        let open = list
            .rows
            .iter()
            .filter(|row| row.open(&today) && !solved(row));
        let open: Vec<_> = open.collect();
        let closed = list
            .rows
            .iter()
            .filter(|row| row.entry.status == Status::Fixed);
        let auto = Settings::load(project.shared.as_deref()).is_ok_and(|it| it.on("auto-fix"));
        let ours = all.iter().filter(|work| work.waits_for_merge());
        let ours = ours.filter_map(|work| Some((pulls.now(work.url.as_ref()?), work.url.clone()?)));
        let ours = ours.filter(|(now, _)| !matches!(now, Now::Merged | Now::Closed));
        let mut ours: Vec<_> = ours.collect();
        ours.sort();
        Ok(Self {
            open: open.len(),
            critical: open.iter().filter(|row| row.entry.critical).count(),
            questions: open.iter().filter(|row| row.asks()).count(),
            today: closed
                .filter(|row| row.entry.fixed_date == Some(&today))
                .count(),
            waiting: if auto {
                turn::waiting(project, &open, &all)
            } else {
                0
            },
            pulls: ours,
            list: address(&project.list),
            running: all
                .into_iter()
                .filter(|work| work.running() && !work.stale())
                .collect(),
        })
    }

    /// What a fix is doing. The words get fewer if there is little room.
    fn fixes(&self, level: usize) -> Vec<Part> {
        let title = [40, 40, 28, 18][level.min(3)];
        let mut parts: Vec<Part> = Vec::new();
        for work in &self.running {
            let (sign, verb, step, color) = match (work.stage, work.round) {
                (Stage::Checking, 1) => ("▸", "checking", " 2 of 2", YELLOW),
                (Stage::Checking, _) => ("▸", "checking", " again", YELLOW),
                (Stage::Passed, _) => ("✓", "checked, not published yet:", "", GREEN),
                (_, 1) => ("▸", "fixing", " 1 of 2", YELLOW),
                _ => ("▸", "correcting", "", YELLOW),
            };
            let row = work.lines.first().and_then(|line| Row::parse(line));
            let text = row.map_or(String::new(), |row| short(row.text(), title));
            let mut part = vec![piece(format!("{sign} {verb} “{text}”"), color)];
            if !step.is_empty() && level < 3 {
                part.push(piece(step, DIM));
            }
            parts.push(part);
        }
        if let Some(part) = parts.last_mut().filter(|_| self.waiting > 0) {
            part.push(piece(format!(", +{} waiting", self.waiting), DIM));
        }
        parts
    }

    fn requests(&self) -> Vec<Part> {
        let number = |url: &str| {
            let number = url.rsplit('/').next().unwrap_or_default();
            format!("#{}", clean(number))
        };
        let groups = self.pulls.chunk_by(|a, b| a.0 == b.0);
        let parts = groups.map(|group| {
            let (before, after, color) = match group[0].0 {
                Now::Ready => ("✓ ready to merge: ", "", GREEN),
                Now::Failing => ("", ": checks failed", RED),
                Now::Conflict => ("", ": merge conflict", RED),
                Now::Draft => ("", ": draft", DIM),
                Now::Running => ("", ": checks are running", DIM),
                Now::Blocked => ("", ": waits on GitHub", DIM),
                Now::Alone => ("", ": merges by itself", DIM),
                _ => ("open: ", "", DIM),
            };
            let mut part = Part::new();
            if !before.is_empty() {
                part.push(piece(before, color));
            }
            for (at, (_, url)) in group.iter().take(NUMBERS).enumerate() {
                if at > 0 {
                    part.push(piece(" ", color));
                }
                part.push(piece(number(url), color).to(url));
            }
            if group.len() > NUMBERS {
                part.push(piece(format!(" +{}", group.len() - NUMBERS), color));
            }
            if !after.is_empty() {
                part.push(piece(after, color));
            }
            part
        });
        parts.collect()
    }

    fn numbers(&self, format: Format, level: usize) -> Vec<Part> {
        let mut parts = Vec::new();
        let mut add = |count: usize, text: String, color| {
            if count > 0 {
                parts.push(vec![piece(text, color).to(&self.list)]);
            }
        };
        let critical = |color| (self.critical, format!("{} critical", self.critical), color);
        let questions = match level {
            0 | 1 => many(self.questions, "question for you", "questions for you"),
            _ => many(self.questions, "question", "questions"),
        };
        let open = match format {
            Format::Row => format!("{} open", self.open),
            _ => many(self.open, "issue", "issues"),
        };
        let (count, text, color) = critical(BOLD_RED);
        // The total explains the other numbers, unless a label does.
        if format == Format::Row {
            add(count, text, color);
            add(self.open, open, "");
        } else {
            add(self.open, open, "");
            add(count, text, color);
        }
        add(self.questions, questions, BLUE);
        if format == Format::Row && self.open == 0 {
            parts.push(vec![piece("nothing open", DIM)]);
        }
        if format == Format::Row && self.today > 0 && level == 0 {
            parts.push(vec![piece(format!("{} solved today", self.today), DIM)]);
        }
        parts
    }

    fn parts(&self, format: Format, level: usize) -> Vec<Part> {
        let news = [self.fixes(level), self.requests()];
        let numbers = self.numbers(format, level);
        match format {
            Format::Row => news.into_iter().flatten().chain(numbers).collect(),
            _ => numbers
                .into_iter()
                .chain(news.into_iter().flatten())
                .collect(),
        }
    }

    fn draw(&self, format: Format, room: usize) -> String {
        let label = "Found Issues  ";
        let room = match format {
            Format::Row => room.saturating_sub(label.len()),
            _ => NARROW,
        };
        let levels = (0..4).map(|level| self.parts(format, level));
        let mut parts = levels.reduce(|best, next| if width(&best) <= room { best } else { next });
        let parts = parts.get_or_insert_default();
        // What is still too much stands at the end.
        while parts.len() > 1 && width(parts) > room {
            parts.pop();
        }
        let between = match format {
            Format::Plain => " · ".to_owned(),
            _ => format!(" {} ", piece("·", DIM).draw(format)),
        };
        let one = |part: &Part| part.iter().map(|it| it.draw(format)).collect::<String>();
        let text = parts.iter().map(one).collect::<Vec<_>>().join(&between);
        match (format, text.is_empty()) {
            (Format::Row, _) => format!("{}  {text}", piece(label.trim_end(), VIOLET).draw(format)),
            (Format::Plain, true) => "0 open".into(),
            (Format::Segment, false) => format!(" | {text}"),
            _ => text,
        }
    }
}

/// The folder of the session, from what the host sends to a status line.
fn told() -> io::Result<PathBuf> {
    let mut text = String::new();
    io::stdin().read_to_string(&mut text)?;
    let about: Value = serde_json::from_str(&text).unwrap_or_default();
    let folder = [&about["workspace"]["current_dir"], &about["cwd"]];
    let folder = folder.into_iter().find_map(Value::as_str);
    folder.map_or_else(env::current_dir, |folder| Ok(folder.into()))
}

pub fn status(args: &[String]) -> io::Result<String> {
    let (mut format, mut folder, mut ask) = (Format::Segment, None, false);
    let mut words = args.iter().map(String::as_str);
    while let Some(word) = words.next() {
        if word == "--ask" {
            ask = true;
            continue;
        }
        let (name, value) = match word.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (word, words.next()),
        };
        match (name, value) {
            ("--format", Some("segment")) => format = Format::Segment,
            ("--format", Some("plain")) => format = Format::Plain,
            ("--format", Some("row")) => format = Format::Row,
            ("--cwd", Some(value)) => folder = Some(value).filter(|value| !value.is_empty()),
            _ => return Err(invalid()),
        }
    }
    let here = match folder {
        Some("-") => told(),
        Some(folder) => Ok(folder.into()),
        None => env::current_dir(),
    };
    let project = here.and_then(|dir: PathBuf| Project::find(&dir));
    // A line that is drawn all the time never complains.
    let Some(project) = project.ok().filter(|p| p.exists() && !p.quiet()) else {
        return Ok(String::new());
    };
    if ask {
        return pulls::ask(&project, pulls::AT_ONCE).map(|()| String::new());
    }
    // The host writes a sign of its own if a line is almost as wide as the window.
    let room = env::var("COLUMNS")
        .ok()
        .and_then(|all| all.trim().parse().ok());
    let room = room.map_or(USUAL, |all: usize| all.saturating_sub(6));
    match Counter::read(&project) {
        Ok(counter) => Ok(counter.draw(format, room)),
        Err(wrong) if format == Format::Plain => Err(wrong),
        // The next command says what is wrong with the list.
        Err(_) => Ok(String::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counter() -> Counter {
        let url = |n: u32| format!("https://github.com/o/r/pull/{n}");
        Counter {
            open: 139,
            critical: 2,
            questions: 10,
            today: 3,
            waiting: 0,
            running: Vec::new(),
            pulls: vec![
                (Now::Ready, url(7)),
                (Now::Failing, url(8)),
                (Now::Failing, url(9)),
            ],
            list: "file:///p/docs/found-issues.md".into(),
        }
    }

    fn bare(text: &str) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some(at) = rest.find('\x1b') {
            out += &rest[..at];
            let end = if rest[at..].starts_with("\x1b]") {
                '\x07'
            } else {
                'm'
            };
            rest = &rest[at + rest[at..].find(end).unwrap() + 1..];
        }
        out + rest
    }

    #[test]
    fn a_row_gets_shorter_with_the_window() {
        let counter = counter();
        let row = |room| bare(&counter.draw(Format::Row, room));
        assert_eq!(
            row(200),
            "Found Issues  ✓ ready to merge: #7 · #8 #9: checks failed · 2 critical · 139 open · 10 questions for you · 3 solved today"
        );
        assert!(row(110).ends_with(" · 139 open · 10 questions for you"));
        assert!(row(98).ends_with(" · 139 open · 10 questions"));
        assert!(
            row(70).ends_with(": checks failed · 2 critical"),
            "{}",
            row(70)
        );
        for room in 20..140 {
            let text = row(room);
            assert!(text.chars().count() <= room.max(36), "{room}: {text}");
        }
    }

    #[test]
    fn a_click_opens_the_list_or_the_pull_request() {
        let text = counter().draw(Format::Row, 200);
        assert!(text
            .contains("\x1b]8;;https://github.com/o/r/pull/7\x07\x1b[32;4m#7\x1b[0m\x1b]8;;\x07"));
        assert!(text.contains(
            "\x1b]8;;file:///p/docs/found-issues.md\x07\x1b[4m139 open\x1b[0m\x1b]8;;\x07"
        ));
        // Another program that measures its line may not know such links.
        assert!(!counter().draw(Format::Segment, 200).contains("\x1b]8"));
        assert!(!counter().draw(Format::Plain, 200).contains('\x1b'));
        let odd = address(Path::new("/a b/ü/docs/found-issues.md"));
        assert_eq!(odd, "file:///a%20b/%C3%BC/docs/found-issues.md");
    }

    #[test]
    fn a_title_ends_after_a_word_and_shows_no_hidden_sign() {
        assert_eq!(short("the `list` is empty", 40), "the list is empty");
        assert_eq!(
            short("an empty list exports no header", 18),
            "an empty list…"
        );
        assert_eq!(short("abcdefghijklmnop", 8), "abcdefgh…");
        assert!(!short("a\x1b]8;;x\x07b", 40).contains('\x1b'));
    }
}
