//! Proof for a single user-requested change. No model calls or checkout writes.
mod checks;
mod runner;
mod snapshot;

use crate::{invalid, project, review};
use checks::Report;
use runner::Suite;
use serde_json::{json, Value};
use snapshot::{Scratch, Snapshot};
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

pub const HELP: &str = "found-issues fix TICKET --case NAME --expect TEXT [--edit /absolute/file]
  [--timeout SECONDS] -- python3 -B -m unittest -v MODULE
  or use -- bats --tap FILE

Only with approval and trusted code. Tests run as you, without an OS sandbox.
Use a current ticket from review N or review next. Choose the full Python test
ID and specific assertion text. For Bats give the exact name and a complete
diagnostic line emitted only by that failed assertion, without the TAP \"# \".
First omit --edit. Proceed only on reproduced. Write a private JSON file
outside Git with {\"old\":\"unique text\",\"new\":\"replacement\"} (64 KiB maximum).
Use one contiguous change at the cited line. Repeat with --edit and the same inputs.
The approved suite must have a passing control and exactly the named failure
on the committed project. The same tests must all pass with the replacement.
Timeout per run is 30 seconds by default (1 to 120). Only checks_passed
returns a patch for human review. Replays only in scratch space. Never changes
your checkout, closes, publishes or retries.";

struct Request<'a> {
    ticket: &'a str,
    number: usize,
    case: &'a str,
    expect: &'a str,
    edit: Option<&'a Path>,
    timeout: Duration,
    suite: Suite<'a>,
}

fn label(s: &str) -> bool {
    s.trim() == s
        && !s.is_empty()
        && s.len() <= 512
        && !s.chars().any(char::is_control)
        && !s.contains(project::unsafe_character)
}

impl<'a> Request<'a> {
    fn parse(args: &'a [String]) -> Option<Self> {
        let (ticket, args) = args.split_first()?;
        let (line, oid) = ticket.split_once('-')?;
        let number = line.parse::<usize>().ok()?;
        if number == 0
            || line != number.to_string()
            || !matches!(oid.len(), 40 | 64)
            || !oid.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return None;
        }
        let separator = args.iter().position(|s| s == "--")?;
        let suite = Suite::parse(&args[separator + 1..])?;
        let (mut case, mut expect, mut edit, mut timeout) = (None, None, None, None);
        for pair in args[..separator].chunks(2) {
            let [key, val] = pair else { return None };
            match key.as_str() {
                "--case" if case.is_none() && label(val) => case = Some(val.as_str()),
                "--expect" if expect.is_none() && label(val) && val.chars().count() >= 4 => {
                    expect = Some(val.as_str())
                }
                "--edit" if edit.is_none() && Path::new(val).is_absolute() => {
                    edit = Some(Path::new(val))
                }
                "--timeout" if timeout.is_none() => {
                    timeout = Some(val.parse::<u64>().ok().filter(|t| (1..=120).contains(t))?)
                }
                _ => return None,
            }
        }
        Some(Self {
            ticket,
            number,
            case: case?,
            expect: expect?,
            edit,
            suite,
            timeout: Duration::from_secs(timeout.unwrap_or(30)),
        })
    }

    fn fresh(&self) -> Result<review::Candidate, &'static str> {
        let selected = review::select(Some(self.number))?;
        if selected.ticket.as_deref() != Some(self.ticket) {
            return Err("Issue or checkout changed, or manual review required. Review again.");
        }
        Ok(selected)
    }

    fn check(
        &self,
        checkout: &Path,
        path: &str,
        snapshot: &Snapshot,
        change: Option<(&str, &[u8])>,
        summary: &mut Value,
    ) -> Result<Report, &'static str> {
        let space = Scratch::new().map_err(|_| "Use a private temporary folder outside Git.")?;
        let dir = space.0.join("project");
        snapshot
            .materialize(&dir, change)
            .map_err(|_| "Cannot safely copy the committed project.")?;
        self.suite.protect_tests(&dir, path, [self.case])?;
        self.fresh()?;
        let start = Instant::now();
        let (code, text) = self.suite.run(checkout, &dir, self.timeout)?;
        snapshot
            .check_files(&dir, change)
            .map_err(|_| "A tracked input changed while testing. Review the suite.")?;
        let report = checks::parse(self.suite.format, &text, code, self.case, self.expect)?;
        self.suite
            .protect_tests(&dir, path, report.cases.iter().map(String::as_str))?;
        *summary = json!({"total":report.cases.len(), "failed":usize::from(report.failed),
                          "milliseconds":start.elapsed().as_millis()});
        Ok(report)
    }

    fn verify(&self, result: &mut Value) -> Result<(), &'static str> {
        let original = self.fresh()?;
        let checkout = project::root().map_err(|_| "Checkout unavailable.")?;
        let label = original.root.join(&original.path);
        let patch_path = label
            .strip_prefix(&checkout)
            .ok()
            .and_then(Path::to_str)
            .filter(|name| project::relative(name))
            .ok_or("Cannot identify the selected file in this checkout.")?;
        let _lock = snapshot::lock(&checkout)
            .map_err(|_| "Another check is active or cannot be ruled out.")?;
        let snapshot = Snapshot::read(&original)
            .map_err(|_| "Need a complete local project without sensitive files or submodules (10,000 files, 64 MiB).")?;
        result["revision"] = json!(original.head);
        result["path"] = json!(patch_path);
        // Freeze the edit before running the suite. Reject invalid proposals
        // without a test run. Execute the candidate only after reproducing.
        let proposal = if let Some(file) = self.edit {
            let data = snapshot.apply(&original, file, &checkout).map_err(|_| {
                "Use one unique JSON edit at the cited line in a separate file outside the checkout."
            })?;
            let patch = snapshot.patch(&original, patch_path, &data).map_err(|_| {
                "Need one contiguous change at the cited line and a replayable patch up to 64 KiB."
            })?;
            Some((data, patch))
        } else {
            None
        };
        let before = self.check(
            &checkout,
            &original.path,
            &snapshot,
            None,
            &mut result["before"],
        )?;
        if !before.failed {
            return Err("Not reproduced. The requested check already passes.");
        }
        self.fresh()?;
        let Some((data, patch)) = proposal else {
            result["status"] = json!("reproduced");
            return Ok(());
        };
        result["attempts"] = json!(1);
        let after = self.check(
            &checkout,
            &original.path,
            &snapshot,
            Some((&original.path, &data)),
            &mut result["after"],
        )?;
        if after.failed || after.cases != before.cases {
            return Err("The regression still fails or the suite changed.");
        }
        self.fresh()?;
        result["status"] = json!("checks_passed");
        result["patch"] = json!(patch);
        result["verified"] = json!(true);
        Ok(())
    }
}

pub fn run(args: &[String]) -> io::Result<Value> {
    let req = Request::parse(args).ok_or_else(invalid)?;
    let mut result = json!({
        "status":"blocked", "case":req.case, "verified":null, "attempts":0,
        "permissions":[], "background_calls":0, "usage":null,
    });
    if let Err(reason) = req.verify(&mut result) {
        result["reason"] = json!(reason);
    }
    Ok(result)
}
