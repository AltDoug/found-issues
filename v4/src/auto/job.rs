//! Shared pieces of one attempt: the models, the private runs and the new cases.
use super::bench::Bench;
use super::host::{Account, Conversation, Usage};
use super::nearby::{Nearby, Suites};
use super::prompts::{Issue, Kind, Verdict};
use super::suite::{Case, Failure, Tool};
use super::Stop;
use crate::project;
use std::path::Path;

const CASE_SECONDS: u64 = 90;
const LINES: usize = 14;

pub struct Models {
    pub editor: String,
    pub critic: String,
}

pub struct Job<'a> {
    pub bench: &'a Bench,
    pub account: &'a Account,
    pub models: &'a Models,
    pub issue: Issue<'a>,
    pub near: &'a Nearby,
    pub suites: &'a Suites<'a>,
    pub private: &'a Path,
    pub stop: &'a Stop,
}

#[derive(Clone)]
pub struct Check {
    pub case: Case,
    pub kind: Kind,
    /// How it failed before the change. Nothing when it passed.
    pub before: Option<Failure>,
    /// Whether the editing model has seen it.
    pub shown: bool,
}

/// What the second model could prove against the last change.
#[derive(Clone)]
pub enum Proof {
    /// It worked before the change and is wrong now.
    Broke(Verdict),
    /// It was wrong before the change and still is.
    Gap(Verdict),
}

impl Proof {
    pub fn verdict(&self) -> &Verdict {
        match self {
            Self::Broke(v) | Self::Gap(v) => v,
        }
    }
}

pub enum Review {
    Passed,
    /// The second model had a doubt that it could not prove with a test.
    Unproven(Verdict),
    /// The tests pass, but this needs a person first.
    Unclear(String),
    Open(Proof),
    /// The second model did not finish.
    Missing,
}

#[derive(Default)]
pub struct Meter {
    pub used: Usage,
    pub requests: usize,
}

impl Meter {
    pub fn add(&mut self, talk: &Conversation) {
        self.used += talk.used;
        self.requests += talk.requests;
    }
}

pub fn lines(failure: &Failure, tool: Tool) -> String {
    let text = &failure.text;
    // Bats names the failed check first. Python ends with it.
    let part = match tool {
        Tool::Bats => &text[..text.len().min(LINES)],
        Tool::Python => &text[text.len().saturating_sub(LINES)..],
    };
    part.iter().map(|s| format!("# {s}\n")).collect::<String>()
}

/// The line that names the failed check.
pub fn reason(failure: &Failure) -> String {
    let named =
        |s: &&String| s.contains("' failed") || s.starts_with("E ") || s.contains("AssertionError");
    failure
        .text
        .iter()
        .find(named)
        .or(failure.text.last())
        .map_or_else(|| "It did not run.".into(), |s| s.trim().to_owned())
}

/// Plain names only. The name becomes part of the project's test file.
fn tidy(name: &str) -> String {
    let text: String = name
        .chars()
        .filter(|c| (' '..='~').contains(c) && !matches!(c, '"' | '\\' | '$' | '`' | '#'))
        .take(110)
        .collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Job<'_> {
    pub fn tool(&self) -> Tool {
        self.near.tool
    }

    pub fn talk(
        &self,
        model: &str,
        rules: &str,
        schema: serde_json::Value,
    ) -> Result<Conversation<'_>, String> {
        let place = (self.private, self.bench.checkout.as_path());
        Conversation::open(self.account, model, rules, schema, place, self.stop)
    }

    pub fn with_tests(&self, checks: &[Check]) -> Result<String, String> {
        let text = self
            .bench
            .text(&self.near.file)
            .ok_or("The test file is missing.")?;
        let cases: Vec<_> = checks.iter().map(|c| c.case.clone()).collect();
        self.tool()
            .add(text, &cases)
            .ok_or_else(|| "A case names a test class that is not in the file.".into())
    }

    /// Run only the new cases. A case missing from the report counts as an error.
    pub fn run_new(
        &self,
        checks: &[Check],
        source: Option<&str>,
    ) -> Result<Vec<Option<Failure>>, String> {
        let file = &self.near.file;
        let tests = self.with_tests(checks)?;
        let names: Vec<_> = checks.iter().map(|c| self.tool().id(&c.case)).collect();
        let mut files = vec![(file.as_str(), tests.as_str())];
        files.extend(source.map(|s| (self.issue.path, s)));
        self.stop.check()?;
        let done = self
            .bench
            .run(self.tool(), file, Some(&names), &files, CASE_SECONDS)?;
        let absent = || Failure {
            asserted: false,
            known: false,
            text: done
                .output
                .lines()
                .rev()
                .take(LINES)
                .map(str::to_owned)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect(),
        };
        Ok(names
            .iter()
            .map(|n| {
                done.results
                    .get(n)
                    .cloned()
                    .unwrap_or_else(|| Some(absent()))
            })
            .collect())
    }

    pub fn output(&self, checks: &[&Check], results: &[&Option<Failure>]) -> String {
        checks
            .iter()
            .zip(results)
            .map(|(c, r)| {
                let (state, text) = match r {
                    None => ("ok", String::new()),
                    Some(f) => ("not ok", lines(f, self.tool())),
                };
                format!("{state} {}\n{text}", c.case.name)
            })
            .collect()
    }

    /// Accept a case only when it can be added to the test file under its own name.
    pub fn check(
        &self,
        kind: Kind,
        name: &str,
        code: String,
        place: String,
        taken: &mut Vec<String>,
    ) -> Result<Check, String> {
        let bad = || "Give every case a short name and its code, as described.".to_owned();
        let mut case = Case {
            name: tidy(name),
            code,
            place: place.trim().to_owned(),
        };
        let valid = match self.tool() {
            Tool::Bats => !case.name.is_empty(),
            Tool::Python => {
                let word = |s: &str| s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                case.name.starts_with("test_")
                    && word(&case.name)
                    && word(&case.place)
                    && case.code.contains(&format!("def {}(", case.name))
            }
        };
        if !valid || case.code.trim().is_empty() || case.code.contains(project::unsafe_character) {
            return Err(bad());
        }
        // Anything more could replace a test or a helper that the project already has.
        if !self.tool().alone(&case) {
            return Err("Every \"code\" holds exactly one case and no other function.".into());
        }
        let file = self.bench.text(&self.near.file).unwrap_or_default();
        if self.tool().inherited(file, &case) {
            return Err(format!(
                "Other test classes build on {}. Put the case in another class.",
                case.place
            ));
        }
        let first = case.name.clone();
        for n in 2.. {
            if !taken.contains(&self.tool().id(&case)) {
                break;
            }
            match self.tool() {
                Tool::Bats => case.name = format!("{first} ({n})"),
                Tool::Python => {
                    let next = format!("{first}_{n}");
                    case.code = case.code.replacen(
                        &format!("def {}(", case.name),
                        &format!("def {next}("),
                        1,
                    );
                    case.name = next;
                }
            }
        }
        taken.push(self.tool().id(&case));
        Ok(Check {
            case,
            kind,
            before: None,
            shown: false,
        })
    }

    pub fn existing_names(&self) -> Vec<String> {
        let text = self.bench.text(&self.near.file).unwrap_or_default();
        self.tool()
            .parse(text)
            .cases
            .into_iter()
            .map(|c| c.0)
            .collect()
    }

    pub fn diff(&self, source: &str) -> Result<String, String> {
        let patch =
            super::diff::patch(self.private, self.issue.path, self.issue.source, source, 6)?;
        let start = patch.find("\n@@").map_or(0, |i| i + 1);
        Ok(patch[start..].to_owned())
    }
}
