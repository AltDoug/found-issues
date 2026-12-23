//! The pull request in plain words. Everything stated here comes from a run.
use super::job::{reason, Meter, Models, Proof, Review};
use super::prompts::Kind;
use super::solve::Solution;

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
    format!("Fix {file}: {}", shorten(symptom, 90 - file.len().min(40)))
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
            "**Reported:** {} (`{}:{}`)\n\n### What was checked\n\n",
            self.symptom, self.path, self.line
        );
        let why = first.before.as_ref().map(reason).unwrap_or_default();
        out += &format!(
            "- The new test “{}” failed on the original code and passes now.\n  Before: `{}`\n",
            first.case.name,
            shorten(&why.replace('`', "'"), 160)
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
        out += &if done.files.is_empty() {
            "- No existing test file could be compared before and after. Rely on the project's own checks.\n".into()
        } else {
            format!(
                "- {} in {} passed before and still pass.\n",
                plural(done.existing, "existing test", "existing tests"),
                plural(done.files.len(), "related file", "related files")
            )
        };
        out += match (&done.review, done.corrected) {
            (Review::Passed, false) => "- A second model looked for an input that breaks the change and found none.\n",
            (Review::Passed, true) => "- A second model found a case that was still wrong. The change now covers it, with a test.\n",
            (Review::Missing, _) => "- The second model did not finish its review.\n",
            (Review::Open(Proof::Broke(_)), _) => "- **A second model proved that the change breaks something that worked.**\n",
            (Review::Open(Proof::Gap(_)), _) => "- **A second model proved that a related case is still wrong.**\n",
        };
        if let Review::Open(proof) = &done.review {
            let v = proof.verdict();
            out += &format!("  Case: {} {}\n", v.input, v.why);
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
    }
}
