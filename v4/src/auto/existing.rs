//! The tests the project already has. A change must not break one that passed before.
use super::bench::Files;
use super::job::{lines, Check, Job};
use super::suite::Results;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

/// A pull request still runs the project's full suite. This only finds the likely breaks early.
const FILE_SECONDS: u64 = 120;
/// The file that gets the new cases has to finish.
const FIRST_SECONDS: u64 = 300;
const START_SECONDS: u64 = 60;

/// What the project's own tests said on the original.
#[derive(Clone, Default)]
pub struct Baseline {
    pub files: BTreeMap<String, Results>,
    /// Files and cases that cannot be compared: skipped, too slow, or not the same twice.
    pub left_out: BTreeSet<String>,
}

impl Baseline {
    pub fn add(&mut self, other: Self) {
        self.files.extend(other.files);
        self.left_out.extend(other.left_out);
    }

    /// Keep the passes that the change repeated, and name what could not be compared.
    fn settle(&mut self, after: &BTreeMap<String, Option<Results>>) {
        for (file, results) in &mut self.files {
            let Some(Some(now)) = after.get(file) else {
                results.clear();
                self.left_out.insert(file.clone());
                continue;
            };
            results.retain(|name, was| {
                let steady = was.is_some() || matches!(now.get(name), Some(None));
                if !steady && !known(now, name) {
                    self.left_out.insert(format!("{name} in {file}"));
                }
                steady
            });
        }
        self.files.retain(|_, results| !results.is_empty());
    }
}

pub enum Compared {
    Fine,
    /// The case that the change breaks, and the same with its code and output.
    Broken(String, String),
    /// Nothing breaks, but a person has to finish the job.
    Unclear(String),
}

/// Cases that should pass and do not. A case that nobody expected may not fail either.
fn broken<'a>(expected: &'a Results, after: &'a Results) -> Vec<&'a String> {
    let lost = expected
        .iter()
        .filter(|(name, failure)| failure.is_none() && !matches!(after.get(*name), Some(None)));
    let extra = after
        .iter()
        .filter(|(name, failure)| failure.is_some() && !expected.contains_key(*name));
    lost.chain(extra).map(|(name, _)| name).collect()
}

/// Whether a test that is marked as a known failure passes now.
fn known(results: &Results, name: &str) -> bool {
    matches!(results.get(name), Some(Some(f)) if f.known)
}

/// The same file twice with the change and once more without it. `None`: it did not finish.
struct Runs<'a> {
    before: Option<&'a Results>,
    /// What passed before, and the new cases.
    expected: &'a Results,
    first: Option<&'a Results>,
    second: Option<&'a Results>,
    original: Option<&'a Results>,
}

impl<'a> Runs<'a> {
    /// The case to blame on the change: it fails both times, and only with the change.
    fn blame(&self) -> Option<&'a String> {
        let Some(second) = self.second else {
            // A file that is too slow on its own says nothing about the change.
            let mut passes = self.expected.iter().filter(|(_, r)| r.is_none());
            return self.original.and(passes.next()).map(|(name, _)| name);
        };
        let first = self.first.map(|r| broken(self.expected, r));
        let twice = |name| first.as_ref().is_none_or(|f| f.contains(&name));
        let fine = |name: &String| match self.original.map(|r| r.get(name)) {
            Some(Some(result)) => result.is_none(),
            // The original does not have this case, or it comes and goes.
            Some(None) => !self.before.is_some_and(|r| r.contains_key(name)),
            None => self.expected.get(name) == Some(&None),
        };
        let mut all = broken(self.expected, second).into_iter();
        all.find(|name| !known(second, name) && twice(name) && fine(name))
    }
}

impl Job<'_> {
    pub fn baseline(&self, files: &[String]) -> Baseline {
        let ran: BTreeMap<_, _> = self.each_file(files, &[]).into_iter().collect();
        let mut out = Baseline::default();
        for file in files {
            match ran.get(file) {
                Some(Some(results)) if results.is_empty() => (),
                Some(Some(results)) => drop(out.files.insert(file.clone(), results.clone())),
                _ => drop(out.left_out.insert(file.clone())),
            }
        }
        out
    }

    /// Run the files side by side, in this order. The first one always runs.
    fn each_file(&self, files: &[String], changes: &Files) -> Vec<(String, Option<Results>)> {
        let workers = std::thread::available_parallelism().map_or(2, |n| (n.get() / 3).clamp(1, 5));
        let next = AtomicUsize::new(0);
        let since = Instant::now();
        let work = || {
            let mut out = Vec::new();
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(file) = files.get(i) else { break };
                let late = i > 0 && since.elapsed().as_secs() > START_SECONDS;
                if late || self.stop.check().is_err() {
                    break;
                }
                let most = match *file == self.near.file {
                    true => FIRST_SECONDS,
                    false => FILE_SECONDS,
                };
                let done = self.bench.run(self.tool(), file, None, changes, most);
                // A test can also end the whole run early and leave no results.
                let done = done.ok().map(|d| d.results);
                let done = done.filter(|r| !r.is_empty() || self.cases(file).is_empty());
                out.push((file.clone(), done));
            }
            out
        };
        std::thread::scope(|s| {
            let all: Vec<_> = (0..workers).map(|_| s.spawn(work)).collect();
            all.into_iter()
                .flat_map(|t| t.join().unwrap_or_default())
                .collect()
        })
    }

    /// Run the project's tests on the change. The file that gets the new cases comes first
    /// and as a whole, the way the project will run it. Afterwards `before` only holds
    /// passes that were seen again, and names everything it had to leave out.
    pub fn compare(
        &self,
        before: &mut Baseline,
        source: &str,
        checks: &[Check],
    ) -> Result<Compared, String> {
        let near = &self.near.file;
        let tests = self.with_tests(checks)?;
        let changes = [(self.issue.path, source), (near.as_str(), tests.as_str())];
        let new: Vec<String> = checks.iter().map(|c| self.tool().id(&c.case)).collect();
        let mut expected = before.files.clone();
        let cases = new.iter().map(|name| (name.clone(), None));
        expected.entry(near.clone()).or_default().extend(cases);
        let mut files = vec![near.clone()];
        files.extend(expected.keys().filter(|f| *f != near).cloned());
        let mut after: BTreeMap<_, _> = self.each_file(&files, &changes).into_iter().collect();
        self.stop.now()?;
        // One bad run of a new case is enough to hold the change back.
        let unsteady = |r: &Results| new.iter().any(|n| !matches!(r.get(n), Some(None)));
        let mut shaky = matches!(after.get(near), Some(Some(r)) if unsteady(r));
        let odd = |file: &String| match after.get(file) {
            Some(Some(results)) => !broken(&expected[file], results).is_empty(),
            Some(None) => !before.left_out.contains(file),
            None => false,
        };
        let suspects: Vec<String> = files.iter().filter(|f| odd(f)).cloned().collect();
        if !suspects.is_empty() {
            let (again, original) = std::thread::scope(|s| {
                let original = s.spawn(|| self.baseline(&suspects));
                let again = self.each_file(&suspects, &changes);
                (again, original.join().unwrap_or_default())
            });
            self.stop.now()?;
            for (file, second) in again {
                let runs = Runs {
                    before: before.files.get(&file),
                    expected: &expected[&file],
                    first: after[&file].as_ref(),
                    second: second.as_ref(),
                    original: original.files.get(&file),
                };
                if let Some(name) = runs.blame() {
                    let text = self.show(&file, name, &tests, second.as_ref());
                    return Ok(Compared::Broken(name.clone(), text));
                }
                shaky |= file == *near && second.as_ref().is_some_and(unsteady);
                after.insert(file, second);
            }
        }
        let marked = after.iter().find_map(|(file, now)| {
            let was = before.files.get(file);
            let was_known = |name: &str| was.is_some_and(|r| known(r, name));
            let now = now.as_ref()?;
            now.keys().find(|n| known(now, n) && !was_known(n)).cloned()
        });
        before.settle(&after);
        Ok(match (after.get(near), marked) {
            (Some(Some(_)), _) if shaky => Compared::Unclear(format!(
                "The new tests do not pass every time when {near} runs as a whole."
            )),
            (Some(Some(_)), None) => Compared::Fine,
            (Some(Some(_)), Some(name)) => Compared::Unclear(format!(
                "{name} is marked as a known failure and passes now. Remove the mark together with this change."
            )),
            _ => Compared::Unclear(format!(
                "{near} did not finish as a whole, so nothing shows that the new tests pass there."
            )),
        })
    }

    fn cases(&self, file: &str) -> Vec<(String, String)> {
        let text = self.bench.text(file).unwrap_or_default();
        self.tool().parse(text).cases
    }

    fn show(&self, file: &str, name: &str, tests: &str, results: Option<&Results>) -> String {
        let cases = match file == self.near.file {
            true => self.tool().parse(tests).cases,
            false => self.cases(file),
        };
        let code = cases.into_iter().find(|c| c.0 == name);
        let code = code.map_or(String::new(), |c| c.1);
        let output = match results.map(|r| r.get(name)) {
            Some(Some(Some(failure))) => lines(failure, self.tool()),
            Some(_) => "# It did not run any more.\n".into(),
            None => "# The test file did not finish any more.\n".into(),
        };
        format!("\n{code}\n\nnot ok {name}\n{output}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auto::suite::Failure;

    fn results(rows: &[(&str, &str)]) -> Results {
        let failure = |known| Failure {
            asserted: true,
            text: Vec::new(),
            known,
        };
        let read = |state: &str| match state {
            "ok" => None,
            state => Some(failure(state == "known")),
        };
        let rows = rows.iter().map(|(name, s)| ((*name).to_owned(), read(s)));
        rows.collect()
    }

    #[test]
    fn a_change_is_blamed_only_for_what_fails_twice_and_never_without_it() {
        let before = results(&[("a", "ok"), ("bad", "no")]);
        let expected = results(&[("a", "ok"), ("bad", "no"), ("new", "ok")]);
        let good = results(&[("a", "ok"), ("bad", "no"), ("new", "ok")]);
        let broke = results(&[("a", "no"), ("bad", "no"), ("new", "ok")]);
        let lost = results(&[("bad", "no"), ("new", "ok")]);
        let late = results(&[("a", "ok"), ("bad", "no"), ("new", "no")]);
        let other = results(&[("a", "no"), ("bad", "no")]);
        let marked = results(&[("a", "known"), ("bad", "no"), ("new", "ok")]);
        let blame = |first, second, original| {
            let runs = Runs {
                before: Some(&before),
                expected: &expected,
                first,
                second,
                original,
            };
            runs.blame().cloned().unwrap_or_default()
        };
        let original = Some(&before);
        assert_eq!(blame(Some(&broke), Some(&broke), original), "a");
        assert_eq!(blame(Some(&lost), Some(&lost), original), "a");
        assert_eq!(blame(Some(&late), Some(&late), original), "new");
        // It fails once, or the original fails now too.
        assert_eq!(blame(Some(&broke), Some(&good), original), "");
        assert_eq!(blame(Some(&late), Some(&broke), original), "");
        assert_eq!(blame(Some(&broke), Some(&broke), Some(&other)), "");
        // The whole file stops. That counts when it still finishes without the change.
        assert_eq!(blame(None, None, original), "a");
        assert_eq!(blame(None, None, None), "");
        assert_eq!(blame(None, Some(&broke), None), "a");
        assert_eq!(blame(Some(&marked), Some(&marked), original), "");
    }

    #[test]
    fn everything_that_was_not_compared_is_named() {
        let mut base = Baseline::default();
        let rows = [("a", "ok"), ("b", "ok"), ("bad", "no"), ("mark", "ok")];
        for file in ["one", "two", "three"] {
            base.files.insert(file.into(), results(&rows));
        }
        let now = results(&[("a", "ok"), ("b", "no"), ("mark", "known")]);
        base.settle(&[("one".into(), Some(now)), ("two".into(), None)].into());
        let left: Vec<_> = base.left_out.iter().map(String::as_str).collect();
        assert_eq!(left, ["b in one", "three", "two"]);
        assert_eq!(base.files.len(), 1);
        assert_eq!(base.files["one"], results(&[("a", "ok"), ("bad", "no")]));
    }
}
