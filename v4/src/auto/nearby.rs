//! Find the test file and the cases that talk about the same things. No model.
use super::excerpt::{blocks, defined, split};
use super::suite::{Parsed, Tool};
use regex_lite::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;

const CASES: usize = 8000;
const SHARED: usize = 9000;
const HELPERS: usize = 5000;

static WORDS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-z_][A-Za-z0-9_-]{2,}").expect("fixed pattern"));
static LOADS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^\s*(?:load ['"]?([\w./-]+)|from \.?(\w+) import|import (\w+))"#)
        .expect("fixed pattern")
});

fn words(text: &str) -> HashSet<&str> {
    WORDS.find_iter(text).map(|m| m.as_str()).collect()
}

pub struct Nearby {
    pub file: String,
    pub tool: Tool,
    /// Setup and helpers of the file and of the helper files it loads.
    pub shared: String,
    pub cases: String,
}

struct Suite<'a> {
    name: &'a str,
    tool: Tool,
    parsed: Parsed,
}

/// Every test file of the project, for one source file.
pub struct Suites<'a> {
    files: BTreeMap<&'a str, &'a str>,
    path: &'a str,
    all: Vec<Suite<'a>>,
}

/// Words to look for, each worth more when few cases use it.
struct Wanted<'a> {
    weights: BTreeMap<&'a str, f64>,
    seen: HashMap<&'a str, f64>,
    total: f64,
    /// How much more a rare word is worth.
    power: i32,
}

impl<'a> Wanted<'a> {
    fn new(words_wanted: Vec<(&'a str, f64)>, power: i32, suites: &'a [Suite]) -> Self {
        let mut out = Self {
            weights: BTreeMap::new(),
            seen: HashMap::new(),
            total: 0.0,
            power,
        };
        for (word, weight) in words_wanted {
            *out.weights.entry(word).or_default() += weight;
        }
        // Imports and helpers count too. A file may name the source only there.
        let parts = |s: &'a Suite| {
            let cases = s.parsed.cases.iter().map(|c| c.1.as_str());
            cases.chain([s.parsed.shared.as_str()])
        };
        for text in suites.iter().flat_map(parts) {
            out.total += 1.0;
            let has = words(text);
            for word in out.weights.keys().filter(|w| has.contains(*w)) {
                *out.seen.entry(word).or_default() += 1.0;
            }
        }
        out
    }

    fn sum(&self, text: &str) -> f64 {
        let has = words(text);
        self.weights
            .iter()
            .filter(|(w, _)| has.contains(*w))
            .filter_map(|(w, k)| {
                self.seen
                    .get(w)
                    .map(|n| k * ((self.total + 1.0) / n).ln().powi(self.power))
            })
            .sum()
    }

    /// The score of a file, and its cases with the closest first.
    fn rank(&self, parsed: &Parsed) -> (f64, Vec<usize>) {
        let mut ranked: Vec<(f64, &str, usize)> = parsed
            .cases
            .iter()
            .enumerate()
            .map(|(k, (name, text))| {
                let length = text.chars().count() as f64;
                (self.sum(text) / (1.0 + length / 4000.0), name.as_str(), k)
            })
            .collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(a.1)));
        let best: f64 = ranked.iter().take(3).map(|r| r.0).sum();
        let score = best + 0.5 * self.sum(&parsed.shared);
        (score, ranked.into_iter().map(|r| r.2).collect())
    }
}

/// Words of the report count three times, names four times and words near the line once.
fn wanted<'a>(
    path: &'a str,
    line: usize,
    source: &'a str,
    symptom: &'a str,
) -> Vec<(&'a str, f64)> {
    let lines = split(source);
    let at = line - 1;
    let mut out: Vec<(&str, f64)> = words(symptom).into_iter().map(|w| (w, 3.0)).collect();
    let mut start = at.saturating_sub(12);
    let mut named = HashSet::new();
    if let Some(home) = blocks(&lines).into_iter().find(|r| r.contains(&at)) {
        start = start.max(home.start);
        named = super::excerpt::names(lines[home.start].split('(').next().unwrap_or_default());
    }
    let file = path.rsplit('/').next().unwrap_or(path);
    named.extend([file, file.rsplit_once('.').map_or(file, |(stem, _)| stem)]);
    out.extend(named.into_iter().map(|w| (w, 4.0)));
    let near: HashSet<&str> = lines[start..(at + 13).min(lines.len())]
        .iter()
        .flat_map(|s| words(s))
        .collect();
    out.extend(near.into_iter().map(|w| (w, 1.0)));
    out
}

/// Setup first, then the shared code the shown cases use, in file order.
fn helpers(shared: &str, used_by: &str, budget: usize) -> String {
    let text = format!("{shared}\n");
    let lines = split(&text);
    let parts: Vec<String> = blocks(&lines)
        .into_iter()
        .map(|r| lines[r].concat())
        .collect();
    let mut need = words(used_by);
    need.extend([
        "setup",
        "teardown",
        "load",
        "source",
        "bats_require_minimum_version",
    ]);
    let (mut keep, mut used) = (vec![false; parts.len()], 0);
    for _ in 0..4 {
        for (i, part) in parts.iter().enumerate() {
            let named = part
                .lines()
                .filter_map(defined)
                .chain(part.split_whitespace().next())
                .any(|n| need.contains(n));
            let suite = part.starts_with("class ") && part.contains("Test");
            if !keep[i] && (i == 0 || named || suite) && used + part.len() <= budget {
                keep[i] = true;
                used += part.len();
                need.extend(words(part));
            }
        }
    }
    let mut out = String::new();
    for (i, part) in parts.iter().enumerate() {
        if keep[i] {
            out.push_str(part);
        } else if i > 0 && keep[i - 1] {
            out.push_str("# [...]\n");
        }
    }
    out.trim().to_owned()
}

/// Helper files next to the test file that it loads by name.
fn loaded<'a>(
    files: &BTreeMap<&'a str, &'a str>,
    file: &str,
    tool: Tool,
    text: &str,
) -> Vec<&'a str> {
    let folder = Path::new(file).parent().unwrap_or(Path::new(""));
    let mut names: Vec<String> = LOADS
        .captures_iter(text)
        .filter_map(|c| (1..=3).find_map(|i| c.get(i)))
        .map(|m| m.as_str().to_owned())
        .collect();
    if tool == Tool::Python {
        names.insert(0, "conftest".into());
    }
    let mut out = Vec::new();
    for name in names {
        let endings: &[&str] = match tool {
            Tool::Bats => &["", ".bash"],
            Tool::Python => &[".py"],
        };
        let found = endings.iter().find_map(|end| {
            let path = folder.join(format!("{name}{end}"));
            files.get_key_value(path.to_str()?).map(|(k, _)| *k)
        });
        out.extend(found.filter(|f| *f != file && !out.contains(f)));
    }
    out
}

impl<'a> Suites<'a> {
    pub fn new(files: BTreeMap<&'a str, &'a str>, path: &'a str) -> Self {
        let mut all: Vec<Suite> = files
            .iter()
            .filter_map(|(name, text)| {
                let tool = Tool::of(name)?;
                let parsed = tool.parse(text);
                (!parsed.cases.is_empty()).then_some(Suite { name, tool, parsed })
            })
            .collect();
        // Prefer the source's own language. A Python project can still keep Bats tests.
        if path.ends_with(".py") && all.iter().any(|s| s.tool == Tool::Python) {
            all.retain(|s| s.tool == Tool::Python);
        }
        Self { files, path, all }
    }

    /// The test file closest to the report, with the cases and helpers worth showing.
    pub fn nearest(&self, line: usize, source: &str, symptom: &str) -> Option<Nearby> {
        let want = Wanted::new(wanted(self.path, line, source, symptom), 1, &self.all);
        let ranks = self.all.iter().map(|s| (want.rank(&s.parsed), s));
        let ((_, ranked), Suite { name, tool, parsed }) =
            ranks.reduce(|best, next| if next.0 .0 > best.0 .0 { next } else { best })?;
        let (mut picked, mut used) = (Vec::new(), 0);
        for k in ranked {
            let length = parsed.cases[k].1.chars().count();
            if used + length <= CASES || picked.is_empty() {
                picked.push(k);
                used += length;
            }
            if picked.len() == 6 {
                break;
            }
        }
        picked.sort_unstable();
        let cases: Vec<&str> = picked.iter().map(|&k| parsed.cases[k].1.as_str()).collect();
        let cases = cases.join("\n\n");
        let mut shared = helpers(&parsed.shared, &cases, SHARED);
        let used_by = format!("{shared}{cases}");
        shared.push('\n');
        for helper in loaded(&self.files, name, *tool, &parsed.shared) {
            let text = helpers(self.files[helper], &used_by, HELPERS);
            shared.push_str(&format!("\n# from {helper}\n{text}"));
        }
        Some(Nearby {
            file: (*name).to_owned(),
            tool: *tool,
            shared,
            cases,
        })
    }

    /// Test files that are likely to notice a change, judged by the report.
    pub fn related(&self, near: &Nearby, line: usize, source: &str, symptom: &str) -> Vec<String> {
        let words = wanted(self.path, line, source, symptom);
        let skip = std::slice::from_ref(&near.file);
        let mut out = skip.to_vec();
        out.extend(self.noticing(words, near.tool, skip));
        out
    }

    /// More of them, judged by the new tests. They use the project's own names.
    pub fn related_to(&self, tests: &str, near: &Nearby, have: &[String]) -> Vec<String> {
        let words = words(tests).into_iter().map(|w| (w, 1.0)).collect();
        self.noticing(words, near.tool, have)
    }

    fn noticing(&self, wanted: Vec<(&str, f64)>, tool: Tool, skip: &[String]) -> Vec<String> {
        const MOST: usize = 4;
        let want = Wanted::new(wanted, 2, &self.all);
        let others = self.all.iter().filter(|s| s.tool == tool);
        let mut scores: Vec<(f64, &str)> = others
            .filter(|s| !skip.iter().any(|name| name == s.name))
            .map(|s| (want.rank(&s.parsed).0, s.name))
            .filter(|s| s.0 > 0.0)
            .collect();
        scores.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(b.1)));
        let best = scores.into_iter().take(MOST);
        best.map(|(_, name)| name.to_owned()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_closest_test_file_comes_with_its_helpers() {
        let files = BTreeMap::from([
            (
                "tests/rows.bats",
                "load 'kit'\n\nrows() {\n  cut -f1\n}\n\nunused() {\n  :\n}\n\n@test \"rows: keeps the header\" {\n  run rows <<< header\n}\n",
            ),
            ("tests/kit.bash", "fresh_table() {\n  :\n}\n\nsetup() {\n  :\n}\n"),
            ("tests/menu.bats", "@test \"menu: opens\" {\n  run menu\n}\n"),
            ("lib/rows.sh", "rows() {\n  cut -f1\n}\n"),
        ]);
        let source = files["lib/rows.sh"];
        let suites = Suites::new(files, "lib/rows.sh");
        let found = suites.nearest(2, source, "rows drops the header").unwrap();
        assert_eq!(found.file, "tests/rows.bats");
        assert!(found.shared.contains("rows() {") && !found.shared.contains("unused"));
        assert!(
            found.shared.contains("# from tests/kit.bash"),
            "{}",
            found.shared
        );
        assert!(found.cases.starts_with("@test \"rows: keeps the header\""));
        assert_eq!(
            suites.related(&found, 2, source, "rows drops the menu"),
            ["tests/rows.bats", "tests/menu.bats"]
        );
        let have = [found.file.clone()];
        assert_eq!(
            suites.related_to("run menu", &found, &have),
            ["tests/menu.bats"]
        );
        assert!(suites.related_to("unknown", &found, &have).is_empty());
        let none = Suites::new(BTreeMap::new(), "a.py");
        assert!(none.nearest(1, "x = 1\n", "wrong").is_none());
    }
}
