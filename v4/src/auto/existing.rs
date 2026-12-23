//! The tests the project already has. A change must not break one that passed before.
use super::job::{lines, Job};
use super::suite::Results;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

/// A pull request still runs the project's full suite. This only finds the likely breaks early.
const FILE_SECONDS: u64 = 120;
const START_SECONDS: u64 = 60;

/// Results on the original, by test file.
pub type Baseline = BTreeMap<String, Results>;

/// Cases that passed on the original and do not pass now.
fn broken<'a>(before: &'a Results, after: &Results) -> Vec<&'a String> {
    before
        .iter()
        .filter(|(name, failure)| failure.is_none() && !matches!(after.get(*name), Some(None)))
        .map(|(name, _)| name)
        .collect()
}

impl Job<'_> {
    /// Existing results before the change. Files that do not finish are left out.
    pub fn baseline(&self, files: &[String]) -> Baseline {
        self.each_file(files, None)
            .into_iter()
            .filter_map(|(file, results)| Some((file, results.filter(|r| !r.is_empty())?)))
            .collect()
    }

    fn each_file(&self, files: &[String], source: Option<&str>) -> Vec<(String, Option<Results>)> {
        let workers = std::thread::available_parallelism().map_or(2, |n| (n.get() / 3).clamp(1, 5));
        let next = AtomicUsize::new(0);
        let since = Instant::now();
        let changes: Vec<_> = source.map(|s| (self.issue.path, s)).into_iter().collect();
        let work = || {
            let mut out = Vec::new();
            while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                if self.stop.check().is_err() || since.elapsed().as_secs() > START_SECONDS {
                    break;
                }
                let done = self
                    .bench
                    .run(self.tool(), file, None, &changes, FILE_SECONDS);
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

    /// Existing cases that the change breaks, with their code and output.
    /// Forget files that did not run again, so that nothing claims they still pass.
    pub fn breaks(&self, before: &mut Baseline, source: &str) -> Option<String> {
        let files: Vec<String> = before.keys().cloned().collect();
        let after = self.each_file(&files, Some(source));
        before.retain(|file, _| after.iter().any(|(f, _)| f == file));
        let suspects: Vec<String> = after
            .iter()
            .filter(|(f, r)| !broken(&before[f], r.as_ref().unwrap_or(&Results::new())).is_empty())
            .map(|(f, _)| f.clone())
            .collect();
        if suspects.is_empty() {
            return None;
        }
        // Blame the change only when it fails twice and the original passes twice.
        let (again, original) = std::thread::scope(|s| {
            let original = s.spawn(|| self.each_file(&suspects, None));
            (
                self.each_file(&suspects, Some(source)),
                original.join().unwrap_or_default(),
            )
        });
        let original: BTreeMap<_, _> = original.into_iter().collect();
        for (file, results) in again {
            let results = results.unwrap_or_default();
            let passes = original.get(&file).and_then(Option::as_ref);
            let name = broken(&before[&file], &results)
                .into_iter()
                .find(|n| passes.is_some_and(|r| matches!(r.get(*n), Some(None))));
            if let Some(name) = name {
                let cases = self
                    .tool()
                    .parse(self.bench.text(&file).unwrap_or_default())
                    .cases;
                let code = cases
                    .into_iter()
                    .find(|c| c.0 == *name)
                    .map_or(String::new(), |c| c.1);
                let output = results
                    .get(name)
                    .and_then(Option::as_ref)
                    .map_or(String::new(), |f| lines(f, self.tool()));
                return Some(format!("\n{code}\n\nnot ok {name}\n{output}"));
            }
        }
        None
    }
}
