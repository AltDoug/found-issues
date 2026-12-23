//! One issue, from the report to a change that tests and a second model could not break.
use super::excerpt::excerpts;
use super::existing::Baseline;
use super::host::Conversation;
use super::job::{lines, reason, Check, Job, Meter, Proof, Review};
use super::progress;
use super::prompts::{self, Edit, Edits, Kind, Verdict};
use super::suite::Results;
use super::write::Written;
use crate::project;

const REQUESTS: usize = 7;

pub struct Solution {
    pub source: String,
    pub checks: Vec<Check>,
    pub review: Review,
    /// Whether the second model proved a problem that a later edit solved.
    pub corrected: bool,
    /// Existing cases that passed before and after, and how many files hold them.
    pub existing: usize,
    pub files: usize,
}

pub enum Ending {
    Fixed(Box<Solution>),
    Question(String),
    Nothing(String),
}

fn apply(source: &str, edits: &[Edit], shown: &[(usize, String)]) -> Result<String, &'static str> {
    const MATCH: &str = "\"old\" must be copied exactly from a single excerpt and occur only once in the file. Include neighbouring lines when it is not unique. ";
    // Models answer with plain line breaks. Keep the ones the file uses.
    let windows = source.contains("\r\n");
    let adapt = |text: &str| match windows && !text.contains('\r') {
        true => text.replace('\n', "\r\n"),
        false => text.to_owned(),
    };
    let mut spots = Vec::new();
    for e in edits {
        let (old, new) = (adapt(&e.old), adapt(&e.new));
        if old == new {
            return Err("\"old\" and \"new\" are identical. ");
        }
        let at = source.find(&old).filter(|_| !old.is_empty()).ok_or(MATCH)?;
        // Two matches can overlap, so search again from the next character.
        let next = at + old.chars().next().map_or(1, char::len_utf8);
        if source[next..].contains(&old) || !shown.iter().any(|(_, t)| t.contains(&old)) {
            return Err(MATCH);
        }
        if new
            .replace("\r\n", "\n")
            .contains(project::unsafe_character)
        {
            return Err("The edit contains control characters. ");
        }
        spots.push((at, at + old.len(), new));
    }
    spots.sort_unstable();
    if spots.windows(2).any(|w| w[0].1 > w[1].0) {
        return Err(MATCH);
    }
    let mut out = source.to_owned();
    for (from, to, new) in spots.into_iter().rev() {
        out.replace_range(from..to, &new);
    }
    Ok(out)
}

impl Job<'_> {
    pub fn solve(&self, meter: &mut Meter) -> Result<Ending, String> {
        progress("Writing a test that shows the problem");
        let issue = &self.issue;
        let files = self
            .suites
            .related(self.near, issue.line, issue.source, issue.symptom);
        let (tests, before) = std::thread::scope(|s| {
            let before = s.spawn(|| self.baseline(&files));
            (self.write_tests(meter), before.join())
        });
        let checks = match tests {
            Ok(Written::Tests(checks)) => checks,
            Ok(Written::Question(question)) => return Ok(Ending::Question(question)),
            Err(why) => return Ok(Ending::Nothing(why)),
        };
        let before = before.map_err(|_| "The existing tests did not finish normally.")?;
        progress(&format!(
            "The new test fails as reported: {}",
            checks[0].before.as_ref().map_or_else(String::new, reason)
        ));
        let mut attempt = Attempt {
            job: self,
            checks,
            before,
            tried: None,
            kept: None,
            corrected: 0,
        };
        let ending = attempt.run(meter);
        // A change that passed every test stays useful when a later request fails.
        match (ending, attempt.kept.take()) {
            (_, Some(kept)) => Ok(Ending::Fixed(Box::new(attempt.finish(kept)))),
            (Ok(()), None) => Ok(Ending::Nothing("No change passed the tests.".into())),
            (Err(why), None) => Ok(Ending::Nothing(why)),
        }
    }
}

fn passed(results: &Results) -> usize {
    results.values().filter(|r| r.is_none()).count()
}

enum Opinion {
    Fine,
    Unproven(Verdict),
    Proven(Proof, Check),
}

/// A change that passed every test, and how many of the new cases it was tested with.
struct Kept {
    source: String,
    review: Review,
    checks: usize,
}

struct Attempt<'j, 'a> {
    job: &'j Job<'a>,
    checks: Vec<Check>,
    before: Baseline,
    /// The last change that failed a test.
    tried: Option<String>,
    kept: Option<Kept>,
    corrected: usize,
}

impl<'j> Attempt<'j, '_> {
    fn finish(mut self, kept: Kept) -> Solution {
        // A later objection stays out of the test file unless this change solves it.
        self.checks.truncate(kept.checks);
        Solution {
            source: kept.source,
            corrected: self.checks.iter().any(|c| c.kind == Kind::Objection),
            checks: self.checks,
            review: kept.review,
            existing: self.before.values().map(passed).sum(),
            files: self.before.values().filter(|r| passed(r) > 0).count(),
        }
    }

    fn keep(&mut self, source: &str, review: Review) {
        self.kept = Some(Kept {
            source: source.to_owned(),
            review,
            checks: self.checks.len(),
        });
    }

    /// The text the editing model works from. It also decides which excerpts to show.
    fn visible(&self) -> String {
        let tool = self.job.tool();
        let shown = self.checks.iter().filter(|c| c.shown);
        let shown: Vec<_> = shown.map(|c| tool.render(&c.case)).collect();
        format!("{}\n\n{}", self.job.near.shared, shown.join("\n\n"))
    }

    /// Ask for the first change. Meanwhile run more existing tests on the original.
    fn first_answer(&mut self, editor: &mut Conversation, message: &str) -> Result<String, String> {
        let job = self.job;
        let tests: Vec<_> = self.checks.iter().map(|c| c.case.code.as_str()).collect();
        let have: Vec<String> = self.before.keys().cloned().collect();
        let files = job.suites.related_to(&tests.join("\n"), job.near, &have);
        let (answer, more) = std::thread::scope(|s| {
            let more = s.spawn(|| job.baseline(&files));
            (editor.ask(message), more.join())
        });
        self.before.extend(more.unwrap_or_default());
        answer
    }

    fn material(&self, parts: &[(usize, String)]) -> String {
        let job = self.job;
        let failure = self.checks[0].before.as_ref();
        let expect = failure.map_or_else(String::new, reason);
        job.issue.ask_for_fix(
            parts,
            &job.near.file,
            &self.visible(),
            &self.checks[0].case.name,
            &expect,
        )
    }

    /// Test one candidate. `None` means that everything passes.
    fn test(&mut self, source: &str) -> Result<Option<String>, String> {
        let job = self.job;
        if self.tried.as_deref() == Some(source) {
            return Ok(Some(prompts::fix_again(
                "This is the same change as before, and it still fails. Find another cause.",
                "",
            )));
        }
        self.tried = Some(source.to_owned());
        let results = match job.run_new(&self.checks, Some(source)) {
            Ok(results) => results,
            Err(why) => {
                job.stop.now()?;
                let why = format!("Your edit was applied, but the tests did not finish. {why}");
                return Ok(Some(prompts::fix_again(&why, "")));
            }
        };
        let failed: Vec<usize> = (0..results.len())
            .filter(|&i| results[i].is_some())
            .collect();
        let output = |at: &[usize]| {
            let checks: Vec<_> = at.iter().map(|&i| &self.checks[i]).collect();
            job.output(
                &checks,
                &at.iter().map(|&i| &results[i]).collect::<Vec<_>>(),
            )
        };
        let seen: Vec<usize> = failed
            .iter()
            .copied()
            .filter(|&i| self.checks[i].shown)
            .collect();
        if !seen.is_empty() {
            return Ok(Some(prompts::fix_again(
                "Your edit was applied to the original file and the visible tests failed. Work out why before you answer.",
                &output(&seen),
            )));
        }
        if let Some(&i) = failed.first() {
            let text = format!(
                "The reported case passes, but this related case still fails on your edit. It is part of the same rule.\n\n{}\n{}\nWork out the rule that covers both.\nReply with only the JSON object with all edits against the original file.",
                job.tool().render(&self.checks[i].case),
                prompts::evidence(&output(&[i]))
            );
            self.checks[i].shown = true;
            return Ok(Some(text));
        }
        if let Some(text) = job.breaks(&mut self.before, source, &self.checks)? {
            return Ok(Some(prompts::fix_again(
                &format!("The new tests pass, but your edit breaks an existing test that passed before.\n{text}"),
                "",
            )));
        }
        Ok(None)
    }

    fn run(&mut self, meter: &mut Meter) -> Result<(), String> {
        let job = self.job;
        let mut editor = job.talk(&job.models.editor, prompts::fix(), prompts::fix_schema())?;
        let mut critic = None;
        let done = self.rounds(&mut editor, &mut critic);
        meter.add(&editor);
        if let Some(critic) = &critic {
            meter.add(critic);
        }
        done
    }

    fn rounds(
        &mut self,
        editor: &mut Conversation,
        critic: &mut Option<Conversation<'j>>,
    ) -> Result<(), String> {
        let job = self.job;
        let parts = excerpts(job.issue.source, job.issue.line, &self.visible())
            .ok_or("The cited line is missing or too long.")?;
        let material = self.material(&parts);
        let first = &self.checks[0];
        let failure = first
            .before
            .as_ref()
            .map_or_else(String::new, |f| lines(f, job.tool()));
        let output = format!("not ok {}\n{failure}", first.case.name);
        let mut message = material.clone() + &prompts::evidence(&output);
        for turn in 0..REQUESTS {
            progress(if turn == 0 {
                "Preparing a fix"
            } else {
                "Correcting the fix"
            });
            let answer = match turn {
                0 => self.first_answer(editor, &message)?,
                _ => editor.ask(&message)?,
            };
            let source = match prompts::read(&answer) {
                Some(Edits { edits }) if edits.is_empty() => break,
                Some(Edits { edits }) => apply(job.issue.source, &edits, &parts),
                None => Err("That was not the requested JSON object with a list of edits."),
            };
            let source = match source {
                Ok(source) => source,
                Err(why) => {
                    message = prompts::fix_again(why, "");
                    continue;
                }
            };
            // The editor may stand by its change when an objection is not justified.
            if self.kept.as_ref().is_some_and(|k| k.source == source) {
                break;
            }
            if let Some(next) = self.test(&source)? {
                message = next;
                continue;
            }
            progress("The tests pass. A second model tries to break the change");
            // Keep this change even if the review cannot finish.
            self.keep(&source, Review::Missing);
            let (proof, check) = match self.review(critic, &material, &source)? {
                Opinion::Fine => {
                    self.keep(&source, Review::Passed);
                    break;
                }
                Opinion::Unproven(doubt) => {
                    self.keep(&source, Review::Unproven(doubt));
                    break;
                }
                Opinion::Proven(proof, check) => (proof, check),
            };
            let found = proof.verdict().clone();
            self.keep(&source, Review::Open(proof));
            if self.corrected > 0 {
                break;
            }
            self.corrected = 1;
            let output = check
                .before
                .as_ref()
                .map_or_else(String::new, |f| lines(f, job.tool()));
            message = prompts::objection(&found, job.tool(), &check.case, &output);
            self.tried = None;
            self.checks.push(check);
        }
        Ok(())
    }

    /// Only a test proves an objection. Words alone never hold a change back.
    fn review(
        &self,
        critic: &mut Option<Conversation<'j>>,
        material: &str,
        source: &str,
    ) -> Result<Opinion, String> {
        let job = self.job;
        let diff = job.diff(source)?;
        let mut message = prompts::review_again(&diff);
        if critic.is_none() {
            let rules = prompts::review(job.tool());
            *critic = Some(job.talk(
                &job.models.critic,
                &rules,
                prompts::review_schema(job.tool()),
            )?);
            message = prompts::ask_for_review(material, &diff);
        }
        let critic = critic.as_mut().expect("opened above");
        let mut doubt = None;
        for _ in 0..2 {
            let answer = critic.ask(&message)?;
            let Some(found) = prompts::read::<Verdict>(&answer) else {
                return Err("The review did not return a verdict.".into());
            };
            if found.verdict == "accept" {
                return Ok(Opinion::Fine);
            }
            match self.prove(&found, source)? {
                Ok((proof, check)) => return Ok(Opinion::Proven(proof, check)),
                Err(next) => message = next,
            }
            doubt = Some(found);
        }
        Ok(doubt.map_or(Opinion::Fine, Opinion::Unproven))
    }

    /// Run the reviewer's case on the change and on the original.
    fn prove(
        &self,
        found: &Verdict,
        source: &str,
    ) -> Result<Result<(Proof, Check), String>, String> {
        let job = self.job;
        let mut taken: Vec<String> = self.checks.iter().map(|c| job.tool().id(&c.case)).collect();
        taken.extend(job.existing_names());
        let check = job.check(
            Kind::Objection,
            &found.name,
            found.code.clone(),
            found.place.clone(),
            &mut taken,
        );
        let mut check = match check {
            Ok(check) => check,
            Err(why) => return Ok(Err(prompts::prove_again(false, &why))),
        };
        let one = std::slice::from_ref(&check);
        let (now, before) = std::thread::scope(|s| {
            let before = s.spawn(|| job.run_new(one, None));
            (job.run_new(one, Some(source)), before.join())
        });
        let runs = now.and_then(|now| Ok((now, before.map_err(|_| "The tests stopped.")??)));
        let (mut now, mut before) = match runs {
            Ok(runs) => runs,
            Err(why) => {
                job.stop.now()?;
                return Ok(Err(prompts::prove_again(false, &why)));
            }
        };
        let (now, before) = (now.remove(0), before.remove(0));
        let failure = match now {
            // A crash proves it too when the same case passed before the change.
            Some(failure) if failure.asserted || before.is_none() => failure,
            Some(failure) => {
                return Ok(Err(prompts::prove_again(
                    false,
                    &lines(&failure, job.tool()),
                )))
            }
            None => return Ok(Err(prompts::prove_again(true, ""))),
        };
        let proof = if before.is_none() {
            Proof::Broke(found.clone())
        } else {
            Proof::Gap(found.clone())
        };
        check.before = Some(failure);
        check.shown = true;
        Ok(Ok((proof, check)))
    }
}
