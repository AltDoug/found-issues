//! Turn what an agent typed into a place and a description.
//! Be generous with the spelling and strict with what ends up in the list.
use crate::name::me;
use crate::project::{real, slashes, Project};
use crate::work::COPIES;
use reader::parse;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

pub const HOW: &str = "log 'path/file:line — what happens, and what should happen'";
const LONGEST: usize = 2000;

#[derive(Debug)]
pub struct Observation {
    pub place: String,
    pub text: String,
    pub suggested: Option<String>,
    /// The place looks like a file that isn't there.
    pub unknown_file: bool,
}

fn wrong(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, why)
}

fn unclear() -> io::Error {
    wrong(&format!("write it like this: {} {HOW}", me()))
}

/// Signs that nobody sees, or that change how the rest of a line is shown.
fn hidden(before: char, sign: char, after: char) -> bool {
    match sign {
        // Persian and Indian words and joined pictures need them, also between a
        // name like API and its ending. A row of them or one in an English word
        // would be a message that only a model reads.
        '\u{200c}' | '\u{200d}' => {
            let word = !before.is_ascii() || (!after.is_ascii() && after.is_alphabetic());
            !word || matches!(before, '\u{200c}' | '\u{200d}')
        }
        // The same for how a picture is drawn, which can begin with a number.
        '\u{fe0e}' | '\u{fe0f}' => {
            let picture = !before.is_ascii() || matches!(before, '#' | '*' | '0'..='9');
            !picture || matches!(before, '\u{200c}' | '\u{200d}' | '\u{fe0e}' | '\u{fe0f}')
        }
        sign => {
            sign.is_control()
                || matches!(sign,
                    '\u{ad}'
                    | '\u{34f}'
                    | '\u{61c}'
                    | '\u{115f}'
                    | '\u{1160}'
                    | '\u{17b4}'
                    | '\u{17b5}'
                    | '\u{180b}'..='\u{180f}'
                    | '\u{200b}'..='\u{200f}'
                    | '\u{2028}'..='\u{202e}'
                    | '\u{2060}'..='\u{206f}'
                    | '\u{3164}'
                    | '\u{fe00}'..='\u{fe0d}'
                    | '\u{feff}'
                    | '\u{ffa0}'
                    | '\u{fff0}'..='\u{fffb}'
                    | '\u{1bca0}'..='\u{1bca3}'
                    | '\u{1d173}'..='\u{1d17a}'
                    | '\u{e0000}'..='\u{e0fff}')
        }
    }
}

/// Text may come from anybody. Show no hidden signs.
pub fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut before = ' ';
    let mut signs = text.chars().peekable();
    while let Some(sign) = signs.next() {
        let after = signs.peek().copied().unwrap_or(' ');
        out.push(if hidden(before, sign, after) {
            '�'
        } else {
            sign
        });
        before = sign;
    }
    out
}

/// Keys and tokens with a well-known shape. The list is part of the project.
pub fn secret(text: &str) -> bool {
    const STARTS: [&str; 16] = [
        "ghp_",
        "gho_",
        "ghs_",
        "ghu_",
        "github_pat_",
        "glpat-",
        "sk-",
        "sk_live_",
        "rk_live_",
        "xoxb-",
        "xoxp-",
        "AKIA",
        "ASIA",
        "AIza",
        "npm_",
        "eyJ",
    ];
    if text.contains("-----BEGIN") && text.contains("PRIVATE KEY") {
        return true;
    }
    text.split(|c: char| !c.is_ascii_alphanumeric() && !"_-.".contains(c))
        .any(|word| {
            word.len() >= 20
                && word.bytes().any(|b| b.is_ascii_digit())
                && word.bytes().any(|b| b.is_ascii_uppercase())
                && STARTS.iter().any(|start| word.starts_with(start))
        })
}

/// What stands there instead.
pub const LEFT_OUT: &str = "(left out, it looks like a key)";

/// "(fixed: soon)" would read like a tag of the list. Keep the words.
fn without_tag_names(text: &str) -> String {
    let mut parts = text.split('(');
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        match part.split_once(':') {
            Some((key, rest)) if parse::is_tag(key.trim()) => {
                // A second colon would make it a tag again.
                out += &format!("({}{}", key.trim(), rest.trim_start_matches(':'));
            }
            _ => out += &format!("({part}"),
        }
    }
    out
}

fn split(text: &str) -> Option<(&str, &str)> {
    // As a compiler writes it: `src/a.py:12: text`.
    let first = text.split_once(' ');
    if let Some((place, rest)) =
        first.and_then(|(place, rest)| Some((place.strip_suffix(':')?, rest)))
    {
        let dash = rest.starts_with(['—', '–', '-']);
        if number(place).1.is_some() && !dash {
            return Some((place, rest));
        }
    }
    for dash in [" — ", " – ", " -- ", " - "] {
        if let Some((place, text)) = text.split_once(dash) {
            return Some((place, text));
        }
    }
    let (place, text) = first?;
    number(place).1.map(|_| (place, text))
}

/// `file:12`, `file:12-15`, `file:12:5` and `file#L12`.
fn number(place: &str) -> (&str, Option<&str>) {
    fn lines(s: &str) -> bool {
        let mut parts = s.split('-');
        parts.clone().count() <= 2
            && parts.all(|n| !n.is_empty() && n.len() < 9 && n.bytes().all(|b| b.is_ascii_digit()))
    }
    if let Some((file, line)) = place.rsplit_once("#L").filter(|(_, line)| lines(line)) {
        return (file, Some(line));
    }
    match place.rsplit_once(':') {
        Some((rest, last)) if lines(last) => match rest.rsplit_once(':') {
            Some((file, line)) if lines(line) => (file, Some(line)),
            _ => (rest, Some(last)),
        },
        _ => (place, None),
    }
}

/// The file or folder that a word means, as it is written in the list.
/// Nothing for the project itself.
pub fn file(project: &Project, cwd: &Path, word: &str) -> io::Result<String> {
    let name = number(word).0;
    Ok(match in_project(project, cwd, name)? {
        Some(path) => path,
        None if cwd.join(name).exists() => String::new(),
        // Not there any more, but it can still have entries.
        None => slashes(Path::new(name.trim_start_matches("./"))),
    })
}

/// Paths in the list start at the folder that holds it.
fn in_project(project: &Project, cwd: &Path, name: &str) -> io::Result<Option<String>> {
    let found = [project.base.join(name), cwd.join(name)];
    let mut found = found.iter().filter(|path| path.is_file() || path.is_dir());
    // `../a.py` can also lead to a file next to the project. Ours goes first.
    let inside = |path: &PathBuf| inside(project, path).transpose();
    match found.clone().find_map(inside) {
        Some(path) => path.map(|path| Some(path).filter(|path| !path.is_empty())),
        None if found.next().is_some() => Err(wrong(&format!("{name} is outside this project"))),
        None => Ok(None),
    }
}

/// The path from the project to this file, or nothing if it is somewhere else.
fn inside(project: &Project, found: &Path) -> io::Result<Option<String>> {
    // Don't resolve links inside the project, but do resolve `..`.
    let mut path = PathBuf::new();
    for part in found.components() {
        match part {
            Component::ParentDir => {
                path.pop();
            }
            Component::CurDir => (),
            part => path.push(part),
        }
    }
    // The same folder can have a second name, like /tmp on a Mac.
    if !path.starts_with(&project.base) {
        path = real(&path)?;
    }
    let path = path.strip_prefix(&project.base).ok().map(slashes);
    // A copy made for a fix goes away. The same file of the project is meant.
    let copy = path.as_deref().and_then(|path| path.strip_prefix(COPIES));
    let file = copy.and_then(|rest| Some(rest.split_once('/')?.1.to_owned()));
    Ok(file.or(path))
}

pub fn observation(project: &Project, cwd: &Path, text: &str) -> io::Result<Observation> {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let shown = clean(&flat);
    let mut signs = flat.chars().zip(shown.chars());
    if let Some((sign, _)) = signs.find(|(sign, shown)| sign != shown) {
        return Err(wrong(&format!(
            "the text contains a sign that nobody sees (U+{:04X}). Leave it out",
            u32::from(sign)
        )));
    }
    if flat.len() > LONGEST {
        return Err(wrong("too long. Keep it under 2,000 characters"));
    }
    if secret(&flat) {
        return Err(wrong(
            "this looks like a key or token. Describe the problem without it, and tell the user",
        ));
    }
    let (place, text) = split(&flat).ok_or_else(unclear)?;
    let place = place.trim_end_matches(':');
    let place = place.trim_matches(['`', '"', '\'', ' ']);
    let (rest, tags) = parse::split_tags(text.trim());
    let mut text = without_tag_names(rest.trim());
    let mut suggested = None;
    for (key, value) in tags {
        if key == "suggested" {
            suggested = Some(crate::list::tag_value(value));
        } else {
            text += &format!(" ({key} {value})");
        }
    }
    if place.is_empty() || !text.contains(char::is_alphanumeric) {
        return Err(unclear());
    }
    let (name, line) = number(place);
    let name = slashes(Path::new(name));
    let known = in_project(project, cwd, &name)?;
    let pathlike = !name.contains(' ') && (name.contains('/') || name.contains('.'));
    let place = match (&known, line) {
        (Some(file), Some(line)) => {
            last_line(project, file, line)?;
            format!("{file}:{line}")
        }
        (Some(file), None) => file.clone(),
        (None, Some(_)) => {
            return Err(wrong(&format!(
                "there is no file {name} in this project. For a topic without a file, leave out the number"
            )))
        }
        (None, None) => without_tag_names(parse::project_path(&name)),
    };
    Ok(Observation {
        place,
        text,
        suggested,
        unknown_file: known.is_none() && pathlike,
    })
}

/// What is in a file, unless it is too large to look into or no usual one.
pub fn content(path: &Path) -> Option<Vec<u8>> {
    let usual = path
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() < 8 * 1024 * 1024);
    usual.then(|| fs::read(path).ok()).flatten()
}

fn last_line(project: &Project, file: &str, line: &str) -> io::Result<()> {
    let Some(bytes) = content(&project.base.join(file)) else {
        return Ok(());
    };
    let count = bytes.split_inclusive(|b| *b == b'\n').count();
    let last = line
        .rsplit('-')
        .next()
        .and_then(|n| n.parse::<usize>().ok());
    match last {
        Some(n) if n > 0 && n <= count.max(1) => Ok(()),
        _ => {
            let word = if count == 1 { "line" } else { "lines" };
            Err(wrong(&format!("{file} has {count} {word}, not {line}")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::Folder;

    fn project(folder: &Folder) -> Project {
        fs::create_dir_all(folder.0.join("src/deep")).unwrap();
        fs::write(folder.0.join("src/a.py"), "one\ntwo\nthree").unwrap();
        Project::find(&folder.0).unwrap()
    }

    #[test]
    fn many_spellings_mean_the_same_place() {
        let folder = Folder::new();
        let project = project(&folder);
        let full = format!("{}/src/a.py:2 — wrong", folder.0.display());
        for text in [
            "src/a.py:2 — wrong",
            "./src/a.py:2 – wrong",
            "`src/a.py:2` -- wrong",
            "src/a.py:2 -  wrong",
            "src/a.py:2: wrong",
            "src/a.py:2 wrong",
            "src/a.py:2: — wrong",
            "src/a.py:2:7 — wrong",
            "src/a.py#L2 — wrong",
            "src/deep/../a.py:2 —\n wrong",
            &full,
        ] {
            let seen = observation(&project, &folder.0, text).unwrap();
            assert_eq!(
                (&*seen.place, &*seen.text),
                ("src/a.py:2", "wrong"),
                "{text}"
            );
        }
        let deep = folder.0.join("src/deep");
        // Another one next to the project must not get in the way.
        let next = folder.0.with_file_name("a.py");
        let ours = fs::File::create_new(&next).is_ok();
        let seen = observation(&project, &deep, "../a.py:1-3 — wrong").unwrap();
        if ours {
            fs::remove_file(&next).unwrap();
        }
        assert_eq!(seen.place, "src/a.py:1-3");
        let text = "src/a.py:2: stops here — should go on";
        let seen = observation(&project, &folder.0, text).unwrap();
        assert_eq!(
            (&*seen.place, &*seen.text),
            ("src/a.py:2", "stops here — should go on")
        );
    }

    #[test]
    fn a_place_can_be_a_file_a_topic_or_something_missing() {
        let folder = Folder::new();
        let project = project(&folder);
        let see = |text| observation(&project, &folder.0, text).unwrap();
        assert_eq!(see("src/a.py — no tests").place, "src/a.py");
        let topic = see("welcome email — the link is old - and long");
        assert_eq!(topic.place, "welcome email");
        assert_eq!(topic.text, "the link is old - and long");
        assert!(!topic.unknown_file);
        assert!(see("docs/setup.md — the README links to it").unknown_file);
    }

    #[test]
    fn wrong_places_say_what_is_wrong() {
        let folder = Folder::new();
        let project = project(&folder);
        for (text, why) in [
            ("src/a.py:4 — x", "has 3 lines"),
            ("src/a.py:0 — x", "has 3 lines"),
            ("src/b.py:4 — x", "no file src/b.py"),
            ("something is off", "write it like this"),
            ("src/a.py:2 — ", "write it like this"),
            ("../..:1 — x", "outside"),
            ("src/a.py:2 — use \u{202e}this", "nobody sees (U+202E)"),
        ] {
            let error = observation(&project, &folder.0, text).unwrap_err();
            assert!(error.to_string().contains(why), "{text}: {error}");
        }
    }

    #[test]
    fn line_count_uses_singular_for_one_line() {
        let folder = Folder::new();
        let project = project(&folder);
        fs::write(folder.0.join("src/one.py"), "only").unwrap();
        fs::write(folder.0.join("src/one_nl.py"), "only\n").unwrap();
        fs::write(folder.0.join("src/empty.py"), "").unwrap();

        assert_eq!(
            observation(&project, &folder.0, "src/one.py:1 — x")
                .unwrap()
                .place,
            "src/one.py:1"
        );
        assert_eq!(
            observation(&project, &folder.0, "src/empty.py:1 — x")
                .unwrap()
                .place,
            "src/empty.py:1"
        );
        for (text, expected) in [
            ("src/one.py:99 — x", "src/one.py has 1 line, not 99"),
            ("src/one.py:1-2 — x", "src/one.py has 1 line, not 1-2"),
            ("src/one.py:0 — x", "src/one.py has 1 line, not 0"),
            ("src/one_nl.py:99 — x", "src/one_nl.py has 1 line, not 99"),
            ("src/empty.py:2 — x", "src/empty.py has 0 lines, not 2"),
            ("src/a.py:4 — x", "src/a.py has 3 lines, not 4"),
        ] {
            let error = observation(&project, &folder.0, text).unwrap_err();
            assert_eq!(error.to_string(), expected, "{text}");
        }
    }

    #[test]
    fn keys_and_tag_names_stay_out() {
        let folder = Folder::new();
        let project = project(&folder);
        let key = format!("src/a.py:2 — sends ghp_{}", "aB3".repeat(12));
        assert!(observation(&project, &folder.0, &key).is_err());
        let css = "src/a.py:2 — class sk-spinner-circle-bouncing-1 is unused";
        assert!(observation(&project, &folder.0, css).is_ok());
        let text =
            "src/a.py:2 — prints (fixed: never) and stops (see below) (suggested: use max(a, b))";
        let seen = observation(&project, &folder.0, text).unwrap();
        assert_eq!(
            seen.text,
            "prints (fixed never) and stops (see below) (suggested use max(a, b))"
        );
        let text = "src/a.py:2 — stops (suggested: add a test)";
        let seen = observation(&project, &folder.0, text).unwrap();
        assert_eq!(
            (&*seen.text, seen.suggested.as_deref()),
            ("stops", Some("add a test"))
        );
    }
}
