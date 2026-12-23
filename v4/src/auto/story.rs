//! The pull request in plain words. Everything stated here comes from a run.
use super::job::{reason, Meter, Models, Proof, Review};
use super::prompts::Kind;
use super::solve::Solution;
use regex_lite::{Captures, Regex};
use std::sync::LazyLock;

/// Work here deserves a careful look by a person, whatever the tests say.
const CAREFUL: [&str; 20] = [
    "auth",
    "login",
    "password",
    "secret",
    "token",
    "crypto",
    "permission",
    "payment",
    "billing",
    "invoice",
    "stripe",
    "price",
    "money",
    "migrat",
    "schema",
    "delete",
    "session",
    "security",
    "deploy",
    "autofix",
];

pub fn careful(path: &str, symptom: &str) -> bool {
    let text = format!("{path} {symptom}").to_lowercase();
    CAREFUL.iter().any(|w| text.contains(w))
}

/// Text that does something on GitHub: mentions, issue numbers, links and the words
/// that skip checks. Each pair of groups gets an invisible space in the middle.
static LIVE: LazyLock<Regex> = LazyLock::new(|| {
    let pairs = [
        r"(@)(\w)",
        r"(#)(\d)",
        r"(\bGH)(-\d)",
        "(:)(//)",
        r"(\[)(skip|no|ci|actions)",
        "(skip-checks)(:)",
    ];
    Regex::new(&format!("(?i){}", pairs.join("|"))).expect("fixed pattern")
});

/// The report and the models' words are untrusted. They must not close another issue
/// or notify anyone, not even in a commit message, where Markdown protects nothing.
pub fn plain(text: &str) -> String {
    let safe = LIVE.replace_all(text, |found: &Captures| {
        let parts: Vec<_> = found.iter().skip(1).flatten().map(|m| m.as_str()).collect();
        parts.join("\u{200b}")
    });
    safe.into_owned()
}

/// A block that shows the text as it is, whatever it contains.
fn quote(text: &str) -> String {
    let mut fence = "```".to_owned();
    while text.contains(&fence) {
        fence.push('`');
    }
    format!("{fence}text\n{}\n{fence}\n", plain(text).trim())
}

fn shorten(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.trim_end_matches('.').to_owned();
    }
    let cut: String = text.chars().take(most).collect();
    let end = cut.rfind(' ').unwrap_or(cut.len());
    format!("{}…", cut[..end].trim_end_matches([',', ';', '.', ' ']))
}

pub fn title(path: &str, symptom: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or(path);
    plain(&format!(
        "Fix {file}: {}",
        shorten(symptom, 90 - file.len().min(40))
    ))
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

pub struct Story<'a> {
    pub path: &'a str,
    pub line: usize,
    pub symptom: &'a str,
    pub models: &'a Models,
    pub meter: &'a Meter,
    pub closes: bool,
}

impl Story<'_> {
    pub fn body(&self, done: &Solution) -> String {
        let first = &done.checks[0];
        let failing = |k: Kind| {
            done.checks[1..]
                .iter()
                .filter(|c| c.kind == k && c.before.is_some())
                .count()
        };
        let more = failing(Kind::Related) + failing(Kind::Keeps);
        let worked = done.checks.iter().filter(|c| c.before.is_none()).count();
        let mut out = format!(
            "**Reported** at `{}:{}`\n\n{}\n### What was checked\n\n",
            plain(self.path),
            self.line,
            quote(self.symptom)
        );
        let why = first.before.as_ref().map(reason).unwrap_or_default();
        out += &format!(
            "- The new test `{}` failed on the original code and passes now.\n  Before: `{}`\n",
            plain(&first.case.name),
            plain(&shorten(&why.replace('`', "'"), 160))
        );
        if more > 0 {
            let (cases, pass) = if more == 1 {
                ("related case", "passes")
            } else {
                ("related cases", "pass")
            };
            out += &format!("- {more} {cases} failed before and {pass} now.\n");
        }
        if worked > 0 {
            out += &format!(
                "- {} behaviour that already worked.\n",
                if worked == 1 {
                    "1 new case covers".into()
                } else {
                    format!("{worked} new cases cover")
                }
            );
        }
        out += &if done.files == 0 {
            "- No existing test file could be compared before and after. Rely on the project's own checks.\n".into()
        } else {
            format!(
                "- {} in {} passed before and still pass.\n",
                plural(done.existing, "existing test", "existing tests"),
                plural(done.files, "related file", "related files")
            )
        };
        if !done.left_out.is_empty() {
            const MOST: usize = 5;
            let names = done.left_out.iter().take(MOST);
            let names: Vec<_> = names
                .map(|s| format!("`{}`", plain(&s.replace('`', "'"))))
                .collect();
            let more = done.left_out.len().saturating_sub(MOST);
            out += &format!(
                "- Not compared, because of a skip, a time limit or a different result each time: {}{}.\n",
                names.join(", "),
                if more > 0 {
                    format!(" and {more} more")
                } else {
                    String::new()
                }
            );
        }
        out += match (&done.review, done.corrected) {
            (Review::Passed, false) => "- A second model looked for an input that breaks the change and found none.\n",
            (Review::Passed, true) => "- A second model found a problem in the first version. This one covers it, with a test.\n",
            (Review::Unproven(_), _) => "- A second model had a doubt that it could not prove with a test. Judge it yourself:\n",
            (Review::Unclear(_), _) => "- A second model did not look at it yet.\n",
            (Review::Missing, _) => "- The second model did not finish its review.\n",
            (Review::Open(Proof::Broke(_)), _) => "- **A second model proved that the change breaks something that worked.**\n",
            (Review::Open(Proof::Gap(_)), _) => "- **A second model proved that a related case is still wrong.**\n",
        };
        let doubt = match &done.review {
            Review::Open(proof) => Some(proof.verdict()),
            Review::Unproven(doubt) => Some(doubt),
            _ => None,
        };
        if let Some(v) = doubt {
            out += &format!("\n{}", quote(&format!("{} {}", v.input, v.why)));
        }
        if careful(self.path, self.symptom) {
            out += "\n**Please look at this one closely.** It touches an area where a mistake costs more.\n";
        }
        if self.closes {
            out += "\nMerging this also closes the report in the project's issue list.\n";
        }
        let used = self.meter.used;
        out += &format!(
            "\n<sub>Prepared by Found Issues. Nothing merges this on its own. Edits by {}, tests and review by {}. {}, {}k new, {}k repeated and {}k written tokens.</sub>\n",
            self.models.editor,
            self.models.critic,
            plural(self.meter.requests, "request", "requests"),
            used.input.div_ceil(1000),
            used.cached.div_ceil(1000),
            used.output.div_ceil(1000)
        );
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_are_short_and_risky_areas_are_named() {
        let symptom = "`log` refuses a location with a line range such as a.sh:10-14 and says the path is missing, a range should be accepted.";
        let title = title("bin/found-issues", symptom);
        assert!(
            title.starts_with("Fix found-issues: `log` refuses") && title.ends_with('…'),
            "{title}"
        );
        assert!(title.chars().count() <= 100);
        assert!(careful("src/Auth.py", "x") && careful("a.py", "the price is wrong"));
        assert!(!careful("src/rows.py", "drops the last row"));
        let bait = "fixes #12, GH-12 and https://github.com/a/b/issues/3 [skip ci] skip-checks: true @octocat";
        let safe = super::plain(bait);
        for live in ["#1", "GH-1", "://", "[skip", "skip-checks:", "@o"] {
            assert!(
                bait.contains(live) && !safe.contains(live),
                "{live}: {safe}"
            );
        }
        assert_eq!(safe.replace('\u{200b}', ""), bait);
        assert_eq!(
            super::plain("a.sh: `x-y` drops 1 row"),
            "a.sh: `x-y` drops 1 row"
        );
        assert!(super::quote("a\n```\nb").starts_with("````text\n"));
    }
}
