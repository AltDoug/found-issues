//! The tests the project already has. A change must not break one that passed before.
use super::bench::Files;
use super::job::{lines, Check, Job};
use super::suite::Results;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

/// A pull request still runs the project's full suite. This only finds the likely breaks early.
const FILE_SECONDS: u64 = 120;
const START_SECONDS: u64 = 60;

/// Results on the original, by test file.
pub type Baseline = BTreeMap<String, Results>;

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

impl Job<'_> {
    /// Existing results before the change. Files that do not finish are left out.
    pub fn baseline(&self, files: &[String]) -> Baseline {
        self.each_file(files, &[])
            .into_iter()
            .filter_map(|(file, results)| Some((file, results.filter(|r| !r.is_empty())?)))
            .collect()
    }

    fn each_file(&self, files: &[String], changes: &Files) -> Vec<(String, Option<Results>)> {
        let workers = std::thread::available_parallelism().map_or(2, |n| (n.get() / 3).clamp(1, 5));
        let next = AtomicUsize::new(0);
        let since = Instant::now();
        let work = || {
            let mut out = Vec::new();
            while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                if self.stop.check().is_err() || since.elapsed().as_secs() > START_SECONDS {
                    break;
                }
                let done = self
                    .bench
                    .run(self.tool(), file, None, changes, FILE_SECONDS);
                out.push((file.clone(), done.ok().map(|d| d.results)));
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

    /// The case that the change breaks, with its code and output. The test file that gets
    /// the new cases runs as a whole, the way the project will run it. Afterwards `before`
    /// only holds passes that were seen again on the change.
    pub fn breaks(
        &self,
        before: &mut Baseline,
        source: &str,
        checks: &[Check],
    ) -> Result<Option<String>, String> {
        let tests = self.with_tests(checks)?;
        let changes = [
            (self.issue.path, source),
            (self.near.file.as_str(), tests.as_str()),
        ];
        let mut expected = before.clone();
        if let Some(results) = expected.get_mut(&self.near.file) {
            results.extend(checks.iter().map(|c| (self.tool().id(&c.case), None)));
        }
        let files: Vec<String> = expected.keys().cloned().collect();
        let mut after: BTreeMap<_, _> = self
            .each_file(&files, &changes)
            .into_iter()
            .map(|(file, results)| (file, results.unwrap_or_default()))
            .collect();
        let suspects: Vec<String> = after
            .iter()
            .filter(|(file, results)| !broken(&expected[*file], results).is_empty())
            .map(|(file, _)| file.clone())
            .collect();
        if !suspects.is_empty() {
            // Blame the change only when it fails twice and the original passes twice.
            let (again, original) = std::thread::scope(|s| {
                let original = s.spawn(|| self.baseline(&suspects));
                let again = self.each_file(&suspects, &changes);
                (again, original.join().unwrap_or_default())
            });
            for (file, results) in again {
                let results = results.unwrap_or_default();
                let first = broken(&expected[&file], &after[&file]);
                let fine = |name: &String| match before[&file].get(name) {
                    Some(_) => matches!(original.get(&file).and_then(|r| r.get(name)), Some(None)),
                    None => true, // A new case, or one that only exists because of it.
                };
                let name = broken(&expected[&file], &results)
                    .into_iter()
                    .find(|n| first.contains(n) && fine(n));
                if let Some(name) = name {
                    return Ok(Some(self.show(&file, name, &tests, &results)));
                }
                after.insert(file, results);
            }
        }
        before.retain(|file, _| after.contains_key(file));
        for (file, results) in before.iter_mut() {
            results.retain(|name, r| r.is_some() || matches!(after[file].get(name), Some(None)));
        }
        Ok(None)
    }

    fn show(&self, file: &str, name: &str, tests: &str, results: &Results) -> String {
        let text = match file == self.near.file {
            true => tests,
            false => self.bench.text(file).unwrap_or_default(),
        };
        let mut cases = self.tool().parse(text).cases.into_iter();
        let code = cases.find(|c| c.0 == name).map_or(String::new(), |c| c.1);
        let output = results.get(name).and_then(Option::as_ref);
        let output = output.map_or("# It did not finish.\n".into(), |f| lines(f, self.tool()));
        format!("\n{code}\n\nnot ok {name}\n{output}")
    }
}
