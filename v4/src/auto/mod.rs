//! Opt-in fixes that end in a pull request. A person starts each run and merges the result.
mod bench;
mod choice;
mod diff;
mod excerpt;
mod existing;
mod host;
mod job;
mod nearby;
mod prompts;
mod publish;
mod receipts;
mod sandbox;
mod solve;
mod story;
mod suite;
mod write;

use crate::fix::{snapshot, workspace::Workspace};
use crate::{invalid, project, review};
use bench::Bench;
use choice::{Choice, Stop};
use host::Account;
use job::{Job, Meter, Models, Proof, Review};
use publish::{Base, GitHub};
use receipts::Receipts;
use serde_json::{json, Value};
use solve::{Ending, Solution};
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use story::Story;

pub const HELP: &str =
    "found-issues autofix                 Show whether automatic fixes are on in this clone
  autofix on [--with codex|claude] [--daily N] [--editor MODEL] [--critic MODEL]
                                       Show the terms. Repeat with --agree to accept
  autofix run N|next                   Fix the issue on ledger line N, or the next ready one
  autofix run N --trial                Do everything except the branch and pull request
  autofix off                          Stop, also during a run

A run writes a failing test, fixes the cited file, runs the tests in a sandbox and
has a second model try to break the change. Only a change without open problems
becomes a pull request. Nothing is ever merged. A run usually takes 1 to 6 minutes.
Supports Bats and Python tests. Needs Codex or Claude Code with a subscription, and
the GitHub CLI. The last line of output is a JSON result.";

/// Tell a waiting person or agent what happens. The result goes to standard output.
fn progress(text: &str) {
    eprintln!("found-issues: {text}");
}

struct Plan<'a> {
    root: &'a Path,
    choice: Choice,
    stop: Stop,
    trial: bool,
}

/// Everything a run found out, in the order it was found.
struct Record {
    result: Value,
    patch: Option<String>,
}

type Step<T> = Result<T, String>;

fn say(e: &io::Error) -> String {
    e.to_string()
}

pub fn enabled() -> bool {
    let choice = project::root().and_then(|root| Choice::load(&root));
    matches!(choice, Ok(Some(_)))
}

/// One line on what this clone allows.
pub fn mode() -> &'static str {
    match enabled() {
        true => {
            "Pull requests on request. Start one with autofix run N. Nothing merges on its own."
        }
        false => "Tracking only. No automatic fixes or merges.",
    }
}

pub fn run(args: &[String], mut out: impl Write) -> io::Result<()> {
    let root = project::root()?;
    match args {
        [] => choice::report(&root, out),
        [word, rest @ ..] if word == "on" => choice::switch_on(&root, rest, out),
        [word] if word == "off" => choice::switch_off(&root, out),
        [word, number, rest @ ..] if word == "run" => {
            let number = match number.as_str() {
                "next" => None,
                n => Some(n.parse().ok().filter(|n| *n > 0).ok_or_else(invalid)?),
            };
            let trial = match rest {
                [] => false,
                [flag] if flag == "--trial" => true,
                _ => return Err(invalid()),
            };
            writeln!(out, "{}", start(&root, number, trial))
        }
        _ => Err(invalid()),
    }
}

fn start(root: &Path, number: Option<usize>, trial: bool) -> Value {
    let mut record = Record {
        result: json!({"status":"blocked", "requests":0}),
        patch: None,
    };
    let done = prepare(root, trial).and_then(|(plan, receipts)| {
        let done = plan.issue(number, &receipts, &mut record);
        if let Err(why) = done {
            record.result["reason"] = json!(why);
        }
        let saved = receipts.save(&record.result, record.patch.as_deref());
        if let Some(file) = saved.map_err(|e| say(&e))? {
            record.result["patch_file"] = json!(file);
        }
        Ok(())
    });
    if let Err(why) = done {
        record.result["reason"] = json!(why);
    }
    record.result
}

fn prepare(root: &Path, trial: bool) -> Step<(Plan<'_>, Receipts)> {
    if std::env::var("FOUND_ISSUES_AUTOFIX")
        .is_ok_and(|v| matches!(v.as_str(), "off" | "0" | "false" | "no"))
    {
        return Err("Automatic fixes are switched off by FOUND_ISSUES_AUTOFIX.".into());
    }
    let choice = Choice::load(root)
        .map_err(|e| say(&e))?
        .ok_or(choice::OFF)?;
    if crate::upgrade::legacy_active(root).map_err(|e| say(&e))? {
        return Err(choice::LEGACY.into());
    }
    let receipts = Receipts::open(root).map_err(|e| say(&e))?;
    let spent = receipts.spent_today().map_err(|e| say(&e))?;
    if spent >= choice.daily {
        return Err(format!(
            "The limit of {} a day is reached. It starts again at midnight UTC.",
            choice.daily
        ));
    }
    let stop = choice.stop(root);
    let plan = Plan {
        root,
        choice,
        stop,
        trial,
    };
    Ok((plan, receipts))
}

/// Names of one report that survive a move of its line.
struct Named {
    id: String,
    branch: String,
}

impl Named {
    fn of(root: &Path, issue: &review::Candidate) -> Step<Self> {
        let key = format!("{}\0{}", issue.path, issue.symptom);
        let id = project::fingerprint(root, |input| input.write_all(key.as_bytes()))
            .map_err(|e| say(&e))?;
        let file = issue.path.rsplit('/').next().unwrap_or_default();
        let plain: String = file
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect();
        let branch = format!("found-issues/{}-{}", plain.trim_matches('-'), &id[..8]);
        Ok(Self { id, branch })
    }
}

impl Plan<'_> {
    fn issue(&self, number: Option<usize>, receipts: &Receipts, record: &mut Record) -> Step<()> {
        let issue = review::select(number)?;
        record.result["issue"] = json!({"line_no":issue.number, "path":issue.path, "line":issue.lines.start(), "symptom":issue.symptom});
        if let Some(warning) = issue.warning {
            return Err(warning.into());
        }
        let named = Named::of(self.root, &issue)?;
        record.result["issue_id"] = json!(named.id);
        if let Some(url) = receipts.earlier(&named.id).map_err(|e| say(&e))? {
            return Err(format!("This issue already has a pull request: {url}"));
        }
        let _lock =
            snapshot::lock(self.root).map_err(|_| "Another fix is running in this clone.")?;
        let github = if self.trial {
            None
        } else {
            let github = GitHub::signed_in(self.root)?;
            if publish::branch_exists(self.root, &named.branch)? {
                return Err(format!(
                    "The branch {} already exists. Check it first.",
                    named.branch
                ));
            }
            Some(github)
        };
        let base = Base::find(self.root, self.trial)?;
        record.result["base"] = json!(base.revision);
        let prefix = issue
            .root
            .strip_prefix(self.root)
            .map_err(|_| "The checkout changed.")?;
        let inside = |path: &str| prefix.join(path).to_string_lossy().into_owned();
        let source = inside(&issue.path);
        if base.object(self.root, &source)? != self.head(&source)? {
            return Err(format!(
                "{source} differs on {}. Update this branch first.",
                base.branch
            ));
        }
        let ledger = issue
            .ledger
            .strip_prefix(self.root)
            .ok()
            .and_then(Path::to_str)
            .and_then(|path| Some((path.to_owned(), base.read(self.root, path)?)));
        if let Some((path, text)) = &ledger {
            let theirs = [
                text.clone(),
                base.read(self.root, &archive(path)).unwrap_or_default(),
            ];
            let ours = [
                issue.ledger.clone(),
                issue.ledger.with_file_name(publish::ARCHIVE),
            ];
            let ours = ours.map(|file| fs::read_to_string(file).unwrap_or_default());
            if let Some(why) = publish::settled(&theirs, &ours, &issue.path, &issue.symptom) {
                return Err(format!(
                    "The issue list on {} is ahead of yours. {why}",
                    base.branch
                ));
            }
        }
        let workspace = Workspace::pin(None)?;
        let private = workspace.create()?;
        let bench = Bench::open(self.root, &issue.root, &base.revision)?;
        let begun = receipts.begin(&record.result["issue"]);
        begun.map_err(|e| say(&e))?;
        let mut meter = Meter::default();
        let ending = self.solve(&issue, &bench, &private.0, &mut meter);
        record.result["requests"] = json!(meter.requests);
        record.result["usage"] = json!(meter.used);
        let (near, solution) = match ending? {
            (near, Ending::Fixed(solution)) => (near, solution),
            (_, Ending::Question(question)) => {
                record.result["status"] = json!("question");
                record.result["question"] = json!(question);
                return Ok(());
            }
            (_, Ending::Nothing(why)) => {
                self.stop.now()?;
                record.result["status"] = json!("not_fixed");
                return Err(why);
            }
        };
        let old = bench.text(&near).ok_or("The test file is missing.")?;
        let tests = solution.tests(&bench, &near)?;
        let text = bench
            .text(&issue.path)
            .ok_or("The source file is missing.")?;
        let test_file = inside(&near);
        record.patch = Some(
            diff::patch(&private.0, &source, text, &solution.source, 3)?
                + &diff::patch(&private.0, &test_file, old, &tests, 3)?,
        );
        record.result["test"] = json!({"file":test_file, "name":solution.checks[0].case.name, "cases":solution.checks.len()});
        let closed = ledger.and_then(|(path, text)| {
            let text = publish::closed(&text, &issue.raw, &receipts::today())?;
            Some((path, text))
        });
        let models = self.models();
        let story = Story {
            path: &source,
            line: *issue.lines.start() as usize,
            symptom: &issue.symptom,
            models: &models,
            meter: &meter,
            closes: closed.is_some(),
        };
        let body = story.body(&solution);
        record.result["summary"] = json!(body);
        self.stop.now()?;
        match &solution.review {
            Review::Passed | Review::Unproven(_) => (),
            open => {
                record.result["status"] = json!("needs_review");
                return Err(explain(open));
            }
        }
        let Some(github) = github else {
            record.result["status"] = json!("checks_passed");
            return Ok(());
        };
        let mut files = vec![
            (source.clone(), solution.source.as_str()),
            (test_file, tests.as_str()),
        ];
        files.extend(
            closed
                .as_ref()
                .map(|(path, text)| (path.clone(), text.as_str())),
        );
        let title = story::title(&source, &issue.symptom);
        let message = format!("{title}\n\n{}\n", story::plain(&issue.symptom));
        let commit = publish::commit(self.root, &private.0, &base, &files, &message)?;
        // The last moment to stop. After this the branch is visible to others.
        self.stop.now()?;
        progress("Opening the pull request");
        publish::push(self.root, &commit, &named.branch)?;
        record.result["branch"] = json!(named.branch);
        let file = private.0.join("body.md");
        fs::write(&file, &body).map_err(|e| say(&e))?;
        let url = github.open(
            &self.choice.slug,
            &base.branch,
            &named.branch,
            &title,
            &file,
        )?;
        record.result["pull_request"] = json!(url);
        record.result["status"] = json!("pull_request");
        Ok(())
    }

    fn head(&self, path: &str) -> Step<String> {
        let head = Base {
            branch: String::new(),
            revision: "HEAD".into(),
        };
        head.object(self.root, path)
    }

    fn models(&self) -> Models {
        Models {
            editor: self.choice.editor.clone(),
            critic: self.choice.critic.clone(),
        }
    }

    fn solve(
        &self,
        issue: &review::Candidate,
        bench: &Bench,
        private: &Path,
        meter: &mut Meter,
    ) -> Step<(String, Ending)> {
        let source = bench
            .text(&issue.path)
            .ok_or("The source file is missing.")?;
        let line = *issue.lines.start() as usize;
        let suites = nearby::Suites::new(bench.snapshot.texts().collect(), &issue.path);
        let near = suites
            .nearest(line, source, &issue.symptom)
            .ok_or("This project has no Bats or Python tests to build on.")?;
        let account = Account::find(self.choice.provider, private, self.root, &self.stop)?;
        let models = self.models();
        let job = Job {
            bench,
            account: &account,
            models: &models,
            issue: prompts::Issue {
                path: &issue.path,
                line,
                symptom: &issue.symptom,
                source,
            },
            near: &near,
            suites: &suites,
            private,
            stop: &self.stop,
        };
        let ending = job.solve(meter)?;
        Ok((near.file.clone(), ending))
    }
}

/// The file next to the issue list that keeps finished reports.
fn archive(ledger: &str) -> String {
    match ledger.rsplit_once('/') {
        Some((folder, _)) => format!("{folder}/{}", publish::ARCHIVE),
        None => publish::ARCHIVE.into(),
    }
}

fn explain(review: &Review) -> String {
    let (what, v) = match review {
        Review::Open(Proof::Broke(v)) => ("The change breaks something that worked before.", v),
        Review::Open(Proof::Gap(v)) => ("A related case is still wrong.", v),
        Review::Unclear(why) => return why.clone(),
        _ => return "The tests pass, but the second model did not finish its review.".into(),
    };
    format!("{what} {} {}", v.input, v.why)
}

impl Solution {
    fn tests(&self, bench: &Bench, file: &str) -> Step<String> {
        let tool = suite::Tool::of(file).ok_or("Unknown test file.")?;
        let cases: Vec<_> = self.checks.iter().map(|c| c.case.clone()).collect();
        tool.add(bench.text(file).unwrap_or_default(), &cases)
            .ok_or_else(|| "The new tests do not fit the test file.".into())
    }
}
