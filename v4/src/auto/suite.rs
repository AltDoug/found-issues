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

const PYTHON: &str = include_str!("suite.py");

fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches([' ', '\t']).len()
}

/// Lines of the indented block that starts at `from`. Blank lines at the end stay outside.
fn block_end(lines: &[&str], from: usize) -> usize {
    let depth = indent(lines[from]);
    let mut end = from + 1;
    for (i, line) in lines.iter().enumerate().skip(from + 1) {
        if line.trim().is_empty() {
            continue;
        }
        let closes_signature = line.trim_start().starts_with(')') && indent(line) == depth;
        if indent(line) <= depth && !closes_signature {
            break;
        }
        end = i + 1;
    }
    end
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

    /// The existing file with the new cases added. Nothing else changes.
    pub fn add(self, text: &str, cases: &[Case]) -> Option<String> {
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
    while i < lines.len() {
        if let Some(name) = BATS.captures(lines[i]).and_then(|c| c.get(1)) {
            let Some(end) = lines[i..].iter().position(|s| *s == "}") else {
                break;
            };
            cases.push((name.as_str().to_owned(), lines[i..=i + end].join("\n")));
            i += end;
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
    while i < lines.len() {
        if let Some(name) = CLASS.captures(lines[i]).and_then(|c| c.get(1)) {
            class = name.as_str();
        } else if !lines[i].trim().is_empty() && indent(lines[i]) == 0 {
            class = "";
        }
        let Some(name) = METHOD.captures(lines[i]).and_then(|c| c.get(2)) else {
            shared.push(lines[i]);
            i += 1;
            continue;
        };
        // Decorators belong to the case below them.
        let mut from = i;
        while shared
            .last()
            .is_some_and(|s| s.trim_start().starts_with('@') && indent(s) == indent(lines[i]))
        {
            shared.pop();
            from -= 1;
        }
        let end = block_end(lines, i);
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

/// Shift the whole case to the wanted indent, whatever the model used.
fn reindent(code: &str, to: &str) -> String {
    let lines: Vec<&str> = code.trim_matches('\n').split('\n').collect();
    let from = lines.first().map_or(0, |s| indent(s));
    lines
        .iter()
        .map(|s| {
            let cut = indent(s).min(from);
            if s.trim().is_empty() {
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
    let (at, body) = if case.place.is_empty() {
        let main = lines
            .iter()
            .position(|s| s.starts_with("if __name__"))
            .unwrap_or(lines.len());
        let end = lines[..main]
            .iter()
            .rposition(|s| !s.trim().is_empty())
            .map_or(0, |i| i + 1);
        (end, format!("\n\n{}", reindent(&case.code, "")))
    } else {
        let start = lines.iter().position(|s| {
            CLASS
                .captures(s)
                .and_then(|c| c.get(1))
                .is_some_and(|m| m.as_str() == case.place)
        })?;
        let end = block_end(&lines, start);
        let to = lines[start + 1..end]
            .iter()
            .find(|s| !s.trim().is_empty())
            .map_or("    ", |s| &s[..indent(s)]);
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

fn tap(output: &str) -> Option<Results> {
    let mut out = Results::new();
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
                        f.asserted |= text.contains("' failed") && !text.contains("with status");
                        f.text.push(text.to_owned());
                    }
                }
                continue;
            }
        };
        let (_, name) = rest.split_once(' ')?;
        let name = name.split(" # skip").next()?.to_owned();
        failing = bad.then(|| name.clone());
        out.insert(
            name,
            bad.then(|| Failure {
                asserted: false,
                text: Vec::new(),
            }),
        );
    }
    (planned? == out.len()).then_some(out)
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
    }

    #[test]
    fn tap_separates_a_failed_check_from_a_broken_setup() {
        let out = "1..3\nok 1 a\nnot ok 2 b\n# (in test file x.bats, line 3)\n#   `[ 1 -eq 2 ]' failed\nnot ok 3 c\n#   `cp x y' failed with status 1\n";
        let r = tap(out).unwrap();
        assert_eq!(r["a"], None);
        assert!(r["b"].as_ref().unwrap().asserted);
        assert!(!r["c"].as_ref().unwrap().asserted);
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
