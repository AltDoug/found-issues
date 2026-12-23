//! Proof for a single user-requested change. No model calls or checkout writes.
mod checks;
mod handoff;
mod regression;
pub(crate) mod runner;
pub(crate) mod snapshot;
pub(crate) mod workspace;

use crate::{invalid, project, review};
use checks::{Format, Report, Run};
use regression::Regression;
use runner::Suite;
use serde_json::{json, Value};
use snapshot::Snapshot;
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};
use workspace::Workspace;

pub const HELP: &str = "found-issues fix TICKET --case NAME --expect TEXT [--edit /absolute/file]
  [--regression /absolute/test] [--scratch /absolute/dir] [--timeout SECONDS]
  [--patch /absolute/dir/review.patch] [--guard path/to/another_test.py]
  -- python3 -B -m unittest -v MODULE
  or use -- bats --tap FILE

Only with approval and trusted code. Tests run as you, without an OS sandbox.
Use a current ticket from review N or review next. Choose the full Python test
ID and specific assertion text. For Bats give the exact name and a complete
diagnostic line emitted only by that failed assertion, without the TAP \"# \".
First omit --edit. Proceed only on reproduced. Write a private JSON file
outside Git with {\"old\":\"unique text\",\"new\":\"replacement\"} (64 KiB maximum).
Use one contiguous change at the cited line. Repeat with --edit and the same inputs.
The committed suite must have a passing control and exactly the named failure.
The same tests must all pass with the replacement.

For extra coverage use --guard on both runs with a separate committed .py
or .bats file for the same runner. Keep its contents out of the proposal.
Only the candidate runs this additional suite. Every case must be new and pass.

If the test is missing, show it for approval first. Supply one .py or .bats
test outside Git (UTF-8, 64 KiB maximum) with --regression on both commands.
Save it and the edit in a private folder you own (mode 0700).
For restricted hosts use --scratch with that writable folder on both runs.
Never use the checkout. With --edit and permission, add --patch to save
the exact verified diff directly in --scratch. Choose a new .patch file.
JSON then returns patch_file instead of the diff. Never overwrite an existing file.
After -- give passing committed controls only. Each stage runs those first,
then the new test in a separate copy as test_fi_regression.py (use --case
test_fi_regression.Class.test_name) or fi-regression.bats. Use committed
__init__.py files for Python control packages. In a new Bats test, print
the diagnostic once on the failing line. One example is
  [[ \"$output\" == ok ]] || { echo \"wrong output\"; return 1; }
Put the returned proof alongside old and new in the edit JSON.
Review the test separately.

Timeout per run is 30 seconds by default (1 to 120). Only checks_passed
returns a patch for human review. Replays only in scratch space. Never changes
your checkout, closes, publishes or retries.";

struct Request<'a> {
    ticket: &'a str,
    number: usize,
    case: &'a str,
    expect: &'a str,
    edit: Option<&'a Path>,
    regression: Option<&'a Path>,
    scratch: Option<&'a Path>,
    patch: Option<&'a Path>,
    timeout: Duration,
    suite: Suite<'a>,
    guard: Option<Suite<'a>>,
}

struct Project<'a> {
    checkout: &'a Path,
    path: &'a str,
    snapshot: Snapshot,
    regression: Option<Regression>,
    workspace: &'a Workspace,
}

struct Proposal {
    data: Vec<u8>,
    patch: String,
    proof: Option<String>,
}

impl Project<'_> {
    fn propose(
        &self,
        issue: &review::Candidate,
        file: &Path,
        patch_path: &str,
    ) -> Result<Proposal, &'static str> {
        let (data, proof) = self
            .snapshot
            .apply(issue, file, self.checkout, self.regression.is_some())
            .map_err(|_| "Check the private edit file, unique match and required proof.")?;
        if let Some(test) = &self.regression {
            if !proof.as_deref().is_some_and(|key| test.accepts(key)) {
                return Err("Use the proof from an identical approved regression probe.");
            }
        }
        let tmp = self.workspace.create()?;
        let patch = self
            .snapshot
            .patch(issue, patch_path, &data, &tmp)
            .map_err(|_| {
                "Need one contiguous change at the cited line and a replayable patch up to 64 KiB."
            })?;
        Ok(Proposal { data, patch, proof })
    }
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
        let mut guard = None;
        let mut regression = None;
        let mut scratch = None;
        let mut patch = None;
        let (mut case, mut expect, mut edit, mut timeout) = (None, None, None, None);
        for pair in args[..separator].chunks(2) {
            let [key, val] = pair else { return None };
            match key.as_str() {
                "--case" if case.is_none() && label(val) => case = Some(val.as_str()),
                "--guard" if guard.is_none() => guard = Some(suite.guard(val)?),
                "--expect" if expect.is_none() && label(val) && val.chars().count() >= 4 => {
                    expect = Some(val.as_str())
                }
                "--edit" if edit.is_none() && Path::new(val).is_absolute() => {
                    edit = Some(Path::new(val))
                }
                "--regression" if regression.is_none() && Path::new(val).is_absolute() => {
                    regression = Some(Path::new(val))
                }
                "--scratch" if scratch.is_none() && Path::new(val).is_absolute() => {
                    scratch = Some(Path::new(val))
                }
                "--patch" if patch.is_none() && Path::new(val).is_absolute() => {
                    patch = Some(Path::new(val))
                }
                "--timeout" if timeout.is_none() => {
                    timeout = Some(val.parse::<u64>().ok().filter(|t| (1..=120).contains(t))?)
                }
                _ => return None,
            }
        }
        if patch.is_some() && (scratch.is_none() || edit.is_none()) {
            return None;
        }
        Some(Self {
            ticket,
            number,
            case: case?,
            expect: expect?,
            edit,
            regression,
            scratch,
            patch,
            suite,
            guard,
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

    fn run_suite(
        &self,
        project: &Project<'_>,
        change: Option<&[u8]>,
        run: Run,
        suite: &Suite<'_>,
    ) -> Result<Report, &'static str> {
        let space = project.workspace.create()?;
        let dir = space.0.join("project");
        let change = change.map(|data| (project.path, data));
        let change = change.as_slice();
        project
            .snapshot
            .materialize(&dir, change)
            .map_err(|_| "Cannot safely copy the committed project.")?;
        if let Some(test) = &project.regression {
            test.check_slot(&dir)
                .map_err(|_| "Cannot add the regression without shadowing project files.")?;
        }
        // The pilot shares the exact primary file with the proposer. A
        // same-named package can otherwise run in its place during the probe.
        let python_file = |name: &str| {
            project.snapshot.has_python_target(&dir, name) && Suite::unambiguous_import(&dir, name)
        };
        if matches!(self.suite.format, Format::Unittest)
            && self.suite.targets.iter().any(|name| {
                name.ends_with(".py") && (!project.snapshot.is_regular(name) || !python_file(name))
            })
        {
            return Err("Choose an unambiguous committed Python test file.");
        }
        if let Some(guard) = &self.guard {
            let file = &guard.targets[0];
            if !project.snapshot.is_regular(file)
                || (matches!(guard.format, Format::Unittest) && !python_file(file))
            {
                return Err("Use a separate committed guard file for this runner.");
            }
            self.suite.protect_tests(&dir, file, [self.case])?;
            guard.protect_tests(&dir, project.path, [self.case])?;
        }
        if run == Run::Controls
            && matches!(suite.format, Format::Unittest)
            && !suite
                .targets
                .iter()
                .all(|s| project.snapshot.has_python_target(&dir, s))
        {
            return Err("Choose committed Python controls. Packages need an __init__.py.");
        }
        let extra = project
            .regression
            .as_ref()
            .filter(|_| run == Run::Regression);
        if let Some(test) = extra {
            test.stage(&dir)
                .map_err(|_| "Cannot stage the approved test.")?;
        }
        suite.protect_tests(&dir, project.path, [self.case])?;
        self.fresh()?;
        if let Some(test) = &project.regression {
            test.check_inputs(project.checkout, &self.suite.executable)?;
        }
        project.workspace.unchanged()?;
        let (code, text) = suite.run(
            project.checkout,
            &dir,
            self.timeout,
            extra.map(|x| x.file),
            project.snapshot.has_python_cache(),
        )?;
        project.workspace.unchanged()?;
        project
            .snapshot
            .check_files(&dir, change)
            .map_err(|_| "A tracked input changed while testing. Review the suite.")?;
        if let Some(test) = extra {
            if !test.unchanged(&dir).unwrap_or(false) {
                return Err("The additional test changed during execution.");
            }
        }
        if let Some(test) = &project.regression {
            test.check_inputs(project.checkout, &self.suite.executable)?;
        }
        let report = checks::parse(suite.format, run, &text, code, self.case, self.expect)?;
        if run == Run::Controls && matches!(suite.format, Format::Unittest) {
            for case in &report.cases {
                let module = case.rsplitn(3, '.').nth(2);
                if !module.is_some_and(|name| project.snapshot.has_python_target(&dir, name)) {
                    return Err("Choose a control defined in a committed project module.");
                }
            }
        }
        suite.protect_tests(&dir, project.path, report.cases.iter().map(String::as_str))?;
        Ok(report)
    }

    fn check(
        &self,
        project: &Project<'_>,
        change: Option<&[u8]>,
        summary: &mut Value,
    ) -> Result<Report, &'static str> {
        let start = Instant::now();
        let report = if project.regression.is_some() {
            let controls = self.run_suite(project, change, Run::Controls, &self.suite)?;
            let mut regression = self.run_suite(project, change, Run::Regression, &self.suite)?;
            regression.cases.extend(controls.cases);
            regression
        } else {
            self.run_suite(project, change, Run::Combined, &self.suite)?
        };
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
        let workspace = Workspace::pin(self.scratch)?;
        let output = self
            .patch
            .map(|file| handoff::Destination::prepare(file, &workspace))
            .transpose()
            .map_err(|_| {
                "Choose a new .patch file directly inside the private --scratch directory."
            })?;
        let snapshot = Snapshot::read(&original)
            .map_err(|_| "Need a complete local project without sensitive files or submodules (10,000 files, 64 MiB).")?;
        let regression = self
            .regression
            .map(|path| Regression::load(self, path, &checkout, &workspace))
            .transpose()
            .map_err(|_| "Use one approved .py or .bats test in a private folder outside Git. See fix --help.")?;
        let project = Project {
            checkout: &checkout,
            path: &original.path,
            snapshot,
            regression,
            workspace: &workspace,
        };
        result["revision"] = json!(original.head);
        result["path"] = json!(patch_path);
        // Freeze the edit before running the suite. Reject invalid proposals
        // without a test run. Execute the candidate only after reproducing.
        let proposal = self
            .edit
            .map(|file| project.propose(&original, file, patch_path))
            .transpose()?;
        let before = self.check(&project, None, &mut result["before"])?;
        if !before.failed {
            return Err("Not reproduced. The requested check already passes.");
        }
        self.fresh()?;
        // Separate probes can run in separate containers. Preserve the
        // identity of the cases without exposing test names or their output.
        let cases_id = project::fingerprint(&checkout, |input| {
            input.write_all(&serde_json::to_vec(&before.cases)?)
        })
        .map_err(|_| "Cannot identify the approved test cases.")?;
        result["before"]["cases_id"] = json!(cases_id);
        let proof = project
            .regression
            .as_ref()
            .map(|test| test.proof(&cases_id));
        let Some(Proposal {
            data,
            patch,
            proof: supplied,
        }) = proposal
        else {
            result["status"] = json!("reproduced");
            if let Some(key) = proof {
                result["proof"] = json!(key);
            }
            return Ok(());
        };
        if supplied != proof {
            return Err("The selected tests changed since the probe. Review the controls again.");
        }
        result["attempts"] = json!(1);
        let after = self.check(&project, Some(&data), &mut result["after"])?;
        if after.failed || after.cases != before.cases {
            return Err("The regression still fails or the suite changed.");
        }
        result["after"]["cases_id"] = json!(cases_id);
        if let Some(guard) = &self.guard {
            let extra = self
                .run_suite(&project, Some(&data), Run::Controls, guard)
                .map_err(|_| "The independent guard did not pass in full.")?;
            let primary: std::collections::HashSet<_> = after.cases.iter().collect();
            let module = guard.targets[0].trim_end_matches(".py").replace('/', ".");
            if extra.cases.iter().any(|case| {
                primary.contains(case)
                    || (matches!(guard.format, Format::Unittest)
                        && case.rsplitn(3, '.').nth(2) != Some(module.as_str()))
            }) {
                return Err("Use independent guard cases with distinct names.");
            }
            result["guard"] = json!({"total":extra.cases.len(), "failed":0});
        }
        self.fresh()?;
        workspace.unchanged()?;
        if let Some(output) = output {
            output.publish(patch.as_bytes()).map_err(|_| {
                "Could not save the patch. Check the private folder and use a new filename."
            })?;
            result["patch_file"] = json!(output.path);
        } else {
            result["patch"] = json!(patch);
        }
        result["status"] = json!("checks_passed");
        if let Some(key) = proof {
            result["proof"] = json!(key);
        }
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
