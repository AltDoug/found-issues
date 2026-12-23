//! What differs between test tools. Everything else treats a test file the same way.
use regex_lite::Regex;
use std::collections::BTreeMap;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Bats,
    Python,
}

/// A failed case. `asserted` tells a failed check from an error in the test's own setup.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub struct Failure {
    pub asserted: bool,
    pub text: Vec<String>,
    /// The test is marked as a known failure and passes. The mark has to go.
    #[serde(default)]
    pub known: bool,
}

/// Case name to its failure. A pass has none.
pub type Results = BTreeMap<String, Option<Failure>>;

#[derive(Clone, Debug)]
pub struct Case {
    pub name: String,
    pub code: String,
    /// The Python class that gets the method. Empty for a function or a Bats case.
    pub place: String,
}

pub struct Parsed {
    /// Every line outside a test case.
    pub shared: String,
    pub cases: Vec<(String, String)>,
}

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("fixed pattern")
}

static BATS: LazyLock<Regex> = LazyLock::new(|| regex(r#"^@test "(.*)" \{$"#));
static METHOD: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^([ \t]*)(?:async\s+)?def\s+(test\w*)\s*\("));
static CLASS: LazyLock<Regex> = LazyLock::new(|| regex(r"^class\s+(\w+)"));
static BLANKS: LazyLock<Regex> = LazyLock::new(|| regex(r"\n{3,}"));
static HEREDOC: LazyLock<Regex> =
    LazyLock::new(|| regex(r#"(?:^|[^<])<<-?\s*[\\'"]?([A-Za-z_]\w*)"#));
static ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| regex(r"^\w+\+?="));

/// A line that fails in one of these prepares the test. It checks nothing.
const SETUP: [&str; 24] = [
    "cp", "mv", "ln", "rm", "cd", "cat", "tar", "git", "echo", "touch", "mkdir", "chmod", "printf",
    "mktemp", "install", "source", ".", "load", "export", "local", "declare", "curl", "sed", "tee",
];

const PYTHON: &str = include_str!("suite.py");

fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches([' ', '\t']).len()
}

/// How a line of Python starts. Only `Code` lines have an indent that means something.
#[derive(Clone, Copy, PartialEq)]
enum Start {
    Code,
    /// Blank, or nothing but a comment.
    Quiet,
    /// Inside a string over several lines.
    Text,
    /// Inside brackets or after a backslash.
    Continued,
}

fn starts(lines: &[&str]) -> Vec<Start> {
    let (mut quote, mut depth, mut joined) = (None::<&str>, 0_usize, false);
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        let quiet = line.trim().is_empty() || line.trim_start().starts_with('#');
        out.push(match quote {
            Some(_) => Start::Text,
            None if depth > 0 || joined => Start::Continued,
            None if quiet => Start::Quiet,
            None => Start::Code,
        });
        joined = line.trim_end_matches('\r').ends_with('\\');
        let mut rest = *line;
        while let Some(c) = rest.chars().next() {
            let mut step = c.len_utf8();
            if let Some(end) = quote {
                if c == '\\' {
                    step += rest[step..].chars().next().map_or(0, char::len_utf8);
                } else if rest.starts_with(end) {
                    step = end.len();
                    quote = None;
                }
            } else {
                match c {
                    '#' => break,
                    '"' | '\'' => {
                        let marks = ["\"\"\"", "'''", "\"", "'"];
                        quote = marks.into_iter().find(|m| rest.starts_with(m));
                        step = quote.map_or(1, str::len);
                    }
                    '(' | '[' | '{' => depth += 1,
                    ')' | ']' | '}' => depth = depth.saturating_sub(1),
                    _ => (),
                }
            }
            rest = &rest[step..];
        }
        // Only a string in triple quotes, or one that ends in a backslash, goes on.
        if quote.is_some_and(|q| q.len() == 1) && !joined {
            quote = None;
        }
    }
    out
}

/// Lines of the indented block that starts at `from`. Blank lines and comments at
/// the end stay outside.
fn block_end(lines: &[&str], starts: &[Start], from: usize) -> usize {
    let depth = indent(lines[from]);
    let mut end = from + 1;
    for i in from + 1..lines.len() {
        match starts[i] {
            Start::Code if indent(lines[i]) <= depth => break,
            Start::Quiet if lines[i].trim().is_empty() || indent(lines[i]) <= depth => (),
            _ => end = i + 1,
        }
    }
    end
}

/// Whether a line of a shell script is the text of a here-document.
fn heredocs(lines: &[&str]) -> Vec<bool> {
    let mut out = vec![false; lines.len()];
    let mut i = 0;
    while i < lines.len() {
        let word = HEREDOC.captures(lines[i]).and_then(|c| c.get(1));
        let end = word.and_then(|w| {
            let mut rest = lines[i + 1..].iter();
            rest.position(|s| s.trim_start_matches('\t') == w.as_str())
        });
        if let Some(length) = end {
            out[i + 1..=i + 1 + length].fill(true);
            i += length + 1;
        }
        i += 1;
    }
    out
}

impl Tool {
    pub fn of(path: &str) -> Option<Self> {
        let name = path.rsplit('/').next()?;
        if name.ends_with(".bats") {
            return Some(Self::Bats);
        }
        let python = name.ends_with(".py")
            && (name.starts_with("test_") || name.ends_with("_test.py") || name == "tests.py");
        python.then_some(Self::Python)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Bats => "Bats",
            Self::Python => "Python",
        }
    }

    pub fn parse(self, text: &str) -> Parsed {
        let lines: Vec<&str> = text.split('\n').collect();
        let (shared, cases) = match self {
            Self::Bats => bats_cases(&lines),
            Self::Python => python_cases(&lines),
        };
        let shared = shared.join("\n");
        Parsed {
            shared: BLANKS.replace_all(&shared, "\n\n").trim().to_owned(),
            cases,
        }
    }

    /// One case as the project would write it.
    pub fn render(self, case: &Case) -> String {
        match self {
            Self::Bats => format!(
                "@test \"{}\" {{\n{}\n}}",
                case.name,
                case.code.trim_matches('\n')
            ),
            Self::Python => case.code.trim_matches('\n').to_owned(),
        }
    }

    /// Whether the code is this one case and nothing that could replace another.
    pub fn alone(self, case: &Case) -> bool {
        let text = self.render(case);
        let parsed = self.parse(&text);
        let whole = match self {
            Self::Bats => parsed.shared.is_empty(),
            Self::Python => parsed.shared.lines().all(|s| s.starts_with('#')),
        };
        whole && parsed.cases.len() == 1 && parsed.cases[0].0 == case.name
    }

    /// The existing file with the new cases added. Nothing else changes.
    pub fn add(self, text: &str, cases: &[Case]) -> Option<String> {
        if text.contains("\r\n") && !text.replace("\r\n", "").contains('\n') {
            let out = self.add(&text.replace("\r\n", "\n"), cases)?;
            return Some(out.replace('\n', "\r\n"));
        }
        match self {
            Self::Bats => {
                let new: Vec<_> = cases.iter().map(|c| self.render(c)).collect();
                Some(format!(
                    "{}\n\n{}\n",
                    text.trim_end_matches('\n'),
                    new.join("\n\n")
                ))
            }
            Self::Python => cases
                .iter()
                .try_fold(text.to_owned(), |t, c| python_add(&t, c)),
        }
    }

    /// Whether other test classes would run this case too.
    pub fn inherited(self, text: &str, case: &Case) -> bool {
        let base = |s: &str| {
            let inside = s.starts_with("class ").then(|| s.split_once('('));
            let names = inside.flatten().map(|(_, names)| names);
            names.is_some_and(|names| {
                let mut words = names.split(|c: char| !c.is_alphanumeric() && c != '_');
                words.any(|w| w == case.place)
            })
        };
        !case.place.is_empty() && text.lines().any(base)
    }

    /// The name this case has in the results.
    pub fn id(self, case: &Case) -> String {
        if case.place.is_empty() {
            case.name.clone()
        } else {
            format!("{}.{}", case.place, case.name)
        }
    }

    pub fn arguments(self, file: &str, only: Option<&[String]>, report: &str) -> Vec<String> {
        match self {
            Self::Bats => {
                let mut args = vec!["--tap".to_owned()];
                if let Some(names) = only {
                    let names: Vec<_> = names.iter().map(|s| escape(s)).collect();
                    args.extend(["--filter".into(), format!("^({})$", names.join("|"))]);
                }
                args.push(file.into());
                args
            }
            Self::Python => {
                let mut args = vec!["-B".into(), "-c".into(), PYTHON.into()];
                args.extend([report.into(), file.into()]);
                args.extend(only.unwrap_or_default().iter().cloned());
                args
            }
        }
    }

    /// Read the results. `None` means the tool itself did not finish its report.
    pub fn results(self, output: &str, report: Option<&str>) -> Option<Results> {
        match self {
            Self::Bats => tap(output),
            Self::Python => serde_json::from_str(report?).ok(),
        }
    }
}

fn escape(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if r".[]{}()\*+?^$|".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn bats_cases<'a>(lines: &[&'a str]) -> (Vec<&'a str>, Vec<(String, String)>) {
    let (mut shared, mut cases, mut i) = (Vec::new(), Vec::new(), 0);
    let quoted = heredocs(lines);
    while i < lines.len() {
        if let Some(name) = BATS.captures(lines[i]).and_then(|c| c.get(1)) {
            let Some(end) = (i..lines.len()).find(|&k| lines[k] == "}" && !quoted[k]) else {
                break;
            };
            cases.push((name.as_str().to_owned(), lines[i..=end].join("\n")));
            i = end;
        } else {
            shared.push(lines[i]);
        }
        i += 1;
    }
    (shared, cases)
}

fn python_cases<'a>(lines: &[&'a str]) -> (Vec<&'a str>, Vec<(String, String)>) {
    let (mut shared, mut cases, mut i) = (Vec::new(), Vec::new(), 0);
    let mut class = "";
    let starts = starts(lines);
    while i < lines.len() {
        let code = starts[i] == Start::Code;
        if code && indent(lines[i]) == 0 {
            let name = CLASS.captures(lines[i]).and_then(|c| c.get(1));
            class = name.map_or("", |m| m.as_str());
        }
        let name = METHOD.captures(lines[i]).and_then(|c| c.get(2));
        let Some(name) = name.filter(|_| code) else {
            shared.push(lines[i]);
            i += 1;
            continue;
        };
        // Decorators belong to the case below them. They can take several lines.
        let mut from = i;
        while let Some(start) = (0..from).rfind(|&k| starts[k] == Start::Code) {
            let decorator = lines[start].trim_start().starts_with('@');
            let apart = starts[start + 1..from].contains(&Start::Quiet);
            if !decorator || apart || indent(lines[start]) != indent(lines[i]) {
                break;
            }
            shared.truncate(shared.len() - (from - start));
            from = start;
        }
        let end = block_end(lines, &starts, i);
        let (id, note) = if indent(lines[i]) > 0 && !class.is_empty() {
            (
                format!("{class}.{}", name.as_str()),
                format!("# in class {class}\n"),
            )
        } else {
            (name.as_str().to_owned(), String::new())
        };
        cases.push((id, format!("{note}{}", lines[from..end].join("\n"))));
        i = end;
    }
    (shared, cases)
}

/// Shift the whole case to the wanted indent, whatever the model used. Text inside
/// a string stays as it is, because its spaces are part of the value.
fn reindent(code: &str, to: &str) -> String {
    let lines: Vec<&str> = code.trim_matches('\n').split('\n').collect();
    let from = lines.first().map_or(0, |s| indent(s));
    let starts = starts(&lines);
    let parts = lines.iter().zip(starts);
    parts
        .map(|(s, start)| {
            let cut = indent(s).min(from);
            if start == Start::Text {
                (*s).to_owned()
            } else if s.trim().is_empty() {
                String::new()
            } else {
                format!("{to}{}", &s[cut..])
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn python_add(text: &str, case: &Case) -> Option<String> {
    let lines: Vec<&str> = text.split('\n').collect();
    let starts = starts(&lines);
    let mut code = (0..lines.len()).filter(|&i| starts[i] == Start::Code);
    let (at, body) = if case.place.is_empty() {
        let main = code
            .find(|&i| lines[i].starts_with("if __name__"))
            .unwrap_or(lines.len());
        let end = lines[..main]
            .iter()
            .rposition(|s| !s.trim().is_empty())
            .map_or(0, |i| i + 1);
        (end, format!("\n\n{}", reindent(&case.code, "")))
    } else {
        let named = |i: &usize| {
            let name = CLASS.captures(lines[*i]).and_then(|c| c.get(1));
            name.is_some_and(|m| m.as_str() == case.place)
        };
        let start = code.find(named)?;
        let end = block_end(&lines, &starts, start);
        // A class on one line has no body to add to.
        let first = code.next().filter(|&i| i < end)?;
        let to = &lines[first][..indent(lines[first])];
        (end, format!("\n{}", reindent(&case.code, to)))
    };
    let mut out = lines[..at].join("\n");
    out.push('\n');
    out.push_str(&body);
    let rest = lines[at..].join("\n");
    if rest.trim().is_empty() {
        out.push('\n');
    } else {
        out.push('\n');
        out.push_str(&rest);
    }
    Some(out)
}

/// Whether Bats stopped at a check. It prints the failed line and any status above 1.
fn check_failed(text: &str) -> bool {
    let Some((_, line)) = text.split_once('`') else {
        return false;
    };
    let Some(line) = line.strip_suffix("' failed") else {
        return false;
    };
    let first = line.split_whitespace().next().unwrap_or_default();
    !SETUP.contains(&first) && !ASSIGNMENT.is_match(first)
}

/// Skipped cases are left out. They show nothing.
fn tap(output: &str) -> Option<Results> {
    let (mut out, mut seen) = (Results::new(), 0);
    let mut failing: Option<String> = None;
    let mut planned = None;
    for line in output.lines() {
        if let Some(n) = line.strip_prefix("1..") {
            planned = n.parse::<usize>().ok();
            continue;
        }
        let (bad, rest) = match (line.strip_prefix("ok "), line.strip_prefix("not ok ")) {
            (Some(rest), _) => (false, rest),
            (_, Some(rest)) => (true, rest),
            _ => {
                if let (Some(name), Some(text)) = (&failing, line.strip_prefix("# ")) {
                    if let Some(Some(f)) = out.get_mut(name) {
                        f.asserted |= check_failed(text);
                        f.text.push(text.to_owned());
                    }
                }
                continue;
            }
        };
        let (_, name) = rest.split_once(' ')?;
        seen += 1;
        if name.contains(" # skip") {
            failing = None;
            continue;
        }
        let name = name.to_owned();
        failing = bad.then(|| name.clone());
        out.insert(
            name,
            bad.then(|| Failure {
                asserted: false,
                text: Vec::new(),
                known: false,
            }),
        );
    }
    (planned? == seen).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(place: &str, name: &str, code: &str) -> Case {
        Case {
            name: name.into(),
            code: code.into(),
            place: place.into(),
        }
    }

    #[test]
    fn bats_files_round_trip_and_keep_helpers_between_cases() {
        let text = "load 'helpers'\n\n@test \"one\" {\n  true\n}\n\nmock() {\n  :\n}\n\n@test \"two (2)\" {\n  false\n}\n";
        let parsed = Tool::Bats.parse(text);
        assert_eq!(parsed.shared, "load 'helpers'\n\nmock() {\n  :\n}");
        assert_eq!(parsed.cases[1].1, "@test \"two (2)\" {\n  false\n}");
        let out = Tool::Bats
            .add(text, &[case("", "new", "\n  true\n")])
            .unwrap();
        assert_eq!(out, format!("{text}\n@test \"new\" {{\n  true\n}}\n"));
        assert_eq!(escape("two (2)"), r"two \(2\)");
        let text = "@test \"doc\" {\n  cat <<'EOF' > a\n{\n}\nEOF\n  grep x <<< \"$y\"\n}\n@test \"next\" {\n  (( 1 << two ))\n}\n";
        let parsed = Tool::Bats.parse(text);
        assert_eq!((parsed.cases.len(), parsed.shared.as_str()), (2, ""));
        assert!(parsed.cases[0].1.ends_with("\"$y\"\n}"));
        assert!(Tool::Bats.alone(&case("", "a", "  cat <<X\n}\nX\n  true")));
        assert!(!Tool::Bats.alone(&case("", "a", "  true\n}\nsetup() {\n  false")));
    }

    #[test]
    fn tap_separates_a_failed_check_from_a_broken_setup() {
        let out = "1..3\nok 1 a\nnot ok 2 b\n# (in test file x.bats, line 3)\n#   `[ 1 -eq 2 ]' failed\nnot ok 3 c\n#   `cp x y' failed\n";
        let r = tap(out).unwrap();
        assert_eq!(r["a"], None);
        assert!(r["b"].as_ref().unwrap().asserted);
        assert!(!r["c"].as_ref().unwrap().asserted);
        assert!(!check_failed("`jq . x' failed with status 5"));
        assert!(
            !check_failed("`out=\"$(./rows.sh)\"' failed") && check_failed("`fi_has x' failed")
        );
        assert!(tap("1..1\nok 1 a # skip no jq\n").unwrap().is_empty());
        assert_eq!(tap(&out.replace("1..3", "1..4")), None);
        assert_eq!(tap("bats: no such file\n"), None);
    }

    const ROWS: &str = "import unittest\n\n\nclass Rows(unittest.TestCase):\n    def setUp(self):\n        self.x = 1\n\n    @skip\n    def test_a(\n        self,\n    ):\n        pass\n\n    def helper(self):\n        pass\n\n\nclass Other(unittest.TestCase):\n    pass\n\n\nif __name__ == \"__main__\":\n    unittest.main()\n";

    #[test]
    fn python_methods_go_into_the_named_class() {
        let parsed = Tool::Python.parse(ROWS);
        assert_eq!(parsed.cases.len(), 1);
        assert_eq!(parsed.cases[0].0, "Rows.test_a");
        assert!(parsed.cases[0]
            .1
            .starts_with("# in class Rows\n    @skip\n    def test_a("));
        assert!(parsed.shared.contains("def helper") && !parsed.shared.contains("@skip"));
        let new = case("Rows", "test_b", "def test_b(self):\n    assert self.x\n");
        let out = Tool::Python.add(ROWS, std::slice::from_ref(&new)).unwrap();
        let method = "    def helper(self):\n        pass\n\n    def test_b(self):\n        assert self.x\n\n\nclass Other";
        assert!(out.contains(method), "{out}");
        assert_eq!(Tool::Python.id(&new), "Rows.test_b");
        assert!(Tool::Python
            .add(ROWS, &[case("Gone", "test_b", "def test_b(self): pass")])
            .is_none());
    }

    #[test]
    fn python_strings_comments_and_long_headers_do_not_move_a_new_method() {
        let text = "class Rows(Extra,\n           TestCase):\n    def test_a(self):\n        x = \"\"\"\nfree text\n\"\"\"\n# old note\n        self.assertTrue(x)\n\n\nclass Other:\n    y = 1\n\nclass Short: pass\n";
        let new = case(
            "Rows",
            "test_b",
            "def test_b(self):\n    x = \"\"\"\\\nA\n  B\"\"\"\n    f(x,\n      1)",
        );
        let out = Tool::Python.add(text, std::slice::from_ref(&new)).unwrap();
        let want = "        self.assertTrue(x)\n\n    def test_b(self):\n        x = \"\"\"\\\nA\n  B\"\"\"\n        f(x,\n          1)\n\n\nclass Other";
        assert!(out.contains(want), "{out}");
        let names: Vec<_> = Tool::Python
            .parse(&out)
            .cases
            .into_iter()
            .map(|c| c.0)
            .collect();
        assert_eq!(names, ["Rows.test_a", "Rows.test_b"]);
        assert!(Tool::Python
            .add(text, &[case("Short", "test_b", &new.code)])
            .is_none());
        assert!(Tool::Python.alone(&new));
        let long =
            "@mark.parametrize(\n    \"x\",\n    [1, 2],\n)\n@other\ndef test_c(x):\n    pass";
        assert!(Tool::Python.alone(&case("", "test_c", long)));
        let mixed = Tool::Python
            .add("import x\r\n", &[case("", "test_c", long)])
            .unwrap();
        assert!(!mixed.replace("\r\n", "").contains('\n') && mixed.contains("@other\r\n"));
        let two = format!("{}\n\ndef test_a(self): pass", new.code);
        assert!(!Tool::Python.alone(&case("Rows", "test_b", &two)));
        let one = starts(&[
            "x = 'it''s' + \"\\\"\" # don't",
            "y = 1",
            "z = 'a \\",
            "b'",
            "w = {",
            "}",
            "v",
        ]);
        let kinds = [
            Start::Code,
            Start::Code,
            Start::Code,
            Start::Text,
            Start::Code,
            Start::Continued,
            Start::Code,
        ];
        assert!(one == kinds);
    }

    #[test]
    fn python_functions_go_before_the_main_guard() {
        let new = case("", "test_c", "    def test_c():\n        assert True");
        let out = Tool::Python.add(ROWS, std::slice::from_ref(&new)).unwrap();
        assert!(
            out.contains("    pass\n\n\ndef test_c():\n    assert True\n\n\nif __name__"),
            "{out}"
        );
        let bare = "def test_a():\n    pass\n";
        let out = Tool::Python.add(bare, &[new]).unwrap();
        assert_eq!(out, format!("{bare}\n\ndef test_c():\n    assert True\n"));
        assert_eq!(Tool::Python.parse(&out).cases.len(), 2);
    }
}
