//! Ask the stronger model for tests before anyone edits the code.
use super::excerpt::excerpts;
use super::job::{Check, Job, Meter};
use super::prompts::{self, Kind, NewTests};

const REQUESTS: usize = 3;

pub enum Written {
    Tests(Vec<Check>),
    /// The report leaves the right result open. Nobody should guess it.
    Question(String),
}

impl Job<'_> {
    fn accept_tests(&self, answer: NewTests) -> Result<Vec<Check>, String> {
        let kinds: Vec<_> = answer.cases.iter().map(|c| c.kind).collect();
        if !(1..=6).contains(&kinds.len())
            || kinds[0] != Kind::Reported
            || kinds[1..].contains(&Kind::Reported)
        {
            return Err("Return the JSON object with one reported case first.".into());
        }
        let mut taken = self.existing_names();
        let mut checks = Vec::new();
        for new in answer.cases {
            checks.push(self.check(new.kind, &new.name, new.code, new.place, &mut taken)?);
        }
        Ok(checks)
    }

    /// Ask for tests until the reported one fails at a check, the same way twice.
    pub fn write_tests(&self, meter: &mut Meter) -> Result<Written, String> {
        let parts = excerpts(self.issue.source, self.issue.line, self.issue.symptom)
            .ok_or("The cited line is missing or too long.")?;
        let rules = prompts::tests(self.tool());
        let mut talk = self.talk(
            &self.models.critic,
            &rules,
            prompts::tests_schema(self.tool()),
        )?;
        let mut message = self.issue.ask_for_tests(&parts, self.near);
        let mut last = String::new();
        for _ in 0..REQUESTS {
            let answer = talk.ask(&message);
            if answer.is_err() {
                meter.add(&talk);
            }
            let answer = answer?;
            let read = prompts::read::<NewTests>(&answer);
            if let Some(question) = read
                .as_ref()
                .map(|r| r.question.trim())
                .filter(|q| !q.is_empty())
            {
                meter.add(&talk);
                return Ok(Written::Question(question.to_owned()));
            }
            let checks = read
                .ok_or_else(|| "Return the JSON object with one reported case first.".to_owned())
                .and_then(|r| self.accept_tests(r));
            let mut checks = match checks {
                Ok(checks) => checks,
                Err(why) => {
                    message.clone_from(&why);
                    last = why;
                    continue;
                }
            };
            let runs = std::thread::scope(|s| {
                let second = s.spawn(|| self.run_new(&checks, None));
                (self.run_new(&checks, None), second.join())
            });
            let (first, second) = match runs {
                (Ok(a), Ok(Ok(b))) => (a, b),
                (Err(why), _) | (_, Ok(Err(why))) => {
                    message = format!("{why} Return the corrected JSON object with all cases.");
                    last = why;
                    continue;
                }
                _ => return Err("The tests did not finish normally.".into()),
            };
            let steady: Vec<bool> = first
                .iter()
                .zip(&second)
                .map(|(a, b)| a.is_none() == b.is_none())
                .collect();
            let problem = match &first[0] {
                None => Some("The reported case passes on the current code. It has to fail because of the reported behaviour."),
                Some(_) if !steady[0] => Some("The reported case does not fail every time."),
                Some(f) if !f.asserted => Some("The reported case stops on an error before a check fails. It has to fail at a check of the reported behaviour."),
                _ => None,
            };
            if let Some(why) = problem {
                let all: Vec<_> = checks.iter().collect();
                message = prompts::tests_again(
                    why,
                    &self.output(&all, &first.iter().collect::<Vec<_>>()),
                );
                last = why.to_owned();
                continue;
            }
            for (i, (check, before)) in checks.iter_mut().zip(first).enumerate() {
                check.shown = i == 0 || before.is_none();
                check.before = before;
            }
            // Drop what proves nothing: a case that changes its mind, stops in its own
            // setup, or calls something right that fails today.
            let mut steady = steady.into_iter();
            checks.retain(|c| {
                let useful = match &c.before {
                    None => true,
                    Some(f) => f.asserted && c.kind != Kind::Keeps,
                };
                steady.next().unwrap_or(false) && useful
            });
            meter.add(&talk);
            return Ok(Written::Tests(checks));
        }
        meter.add(&talk);
        Err(format!("No test showed the reported problem. {last}"))
    }
}
