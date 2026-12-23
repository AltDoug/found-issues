//! Run one test file on a fresh private copy of a commit, with chosen files replaced.
use super::sandbox::{tool, Limits, Sandbox};
use super::suite::{Results, Tool};
use crate::fix::snapshot::Snapshot;
use crate::fix::workspace::Workspace;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub struct Bench {
    /// The whole checkout. Tests cannot read it.
    pub checkout: PathBuf,
    /// The part of it that holds the issue list. Paths are relative to it.
    base: PathBuf,
    pub snapshot: Snapshot,
    workspace: Workspace,
    sandbox: Sandbox,
}

/// Contents that replace committed files, by path.
pub type Files<'a> = [(&'a str, &'a str)];

pub struct Outcome {
    pub results: Results,
    /// The end of what the tool printed. Useful when it stopped before its report.
    pub output: String,
}

impl Drop for Bench {
    fn drop(&mut self) {
        self.sandbox.sweep(&self.workspace.prefix);
    }
}

impl Bench {
    pub fn open(checkout: &Path, base: &Path, revision: &str) -> Result<Self, &'static str> {
        let workspace = Workspace::pin(None)?;
        let sandbox = {
            let probe = workspace.create()?;
            std::fs::create_dir(probe.0.join("profile"))
                .map_err(|_| "Cannot create a private copy.")?;
            Sandbox::find(&probe.0, checkout)?
        };
        let snapshot = Snapshot::at(base, revision).map_err(|_| {
            "Need a complete project without sensitive files or submodules (10,000 files, 64 MiB)."
        })?;
        Ok(Self {
            checkout: checkout.to_owned(),
            base: base.to_owned(),
            snapshot,
            workspace,
            sandbox,
        })
    }

    pub fn text(&self, path: &str) -> Option<&str> {
        self.snapshot
            .texts()
            .find_map(|(p, text)| (p == path).then_some(text))
    }

    /// The project's own interpreter and installed packages, if it has any.
    fn python(&self, file: &str) -> (Option<PathBuf>, Vec<PathBuf>) {
        let folder = self.base.join(file);
        for dir in folder.ancestors().skip(1) {
            if !dir.starts_with(&self.checkout) {
                break;
            }
            for name in [".venv", "venv"] {
                let packages = dir.join(name);
                let program = packages.join("bin/python");
                if program.is_file() {
                    return (Some(program), vec![packages]);
                }
            }
        }
        (tool("python3"), Vec::new())
    }

    fn program(&self, kind: Tool, file: &str) -> Result<(PathBuf, Vec<PathBuf>), &'static str> {
        let (program, packages) = match kind {
            Tool::Bats => (tool("bats"), Vec::new()),
            Tool::Python => self.python(file),
        };
        let program = program.ok_or("The test tool of this project is not installed.")?;
        Ok((program, packages))
    }

    /// Run `file`, or only the named cases of it.
    pub fn run(
        &self,
        kind: Tool,
        file: &str,
        only: Option<&[String]>,
        changes: &Files,
        seconds: u64,
    ) -> Result<Outcome, &'static str> {
        let (program, packages) = self.program(kind, file)?;
        let space = self.workspace.create()?;
        let dir = space.0.join("project");
        let changes: Vec<(&str, &[u8])> = changes.iter().map(|(p, t)| (*p, t.as_bytes())).collect();
        self.snapshot
            .materialize(&dir, &changes)
            .and_then(|()| std::fs::create_dir(space.0.join("profile")))
            .map_err(|_| "Cannot safely copy the committed project.")?;
        let report = space.0.join("report.json");
        let args = kind.arguments(file, only, &report.to_string_lossy());
        let limits = Limits {
            scratch: &space.0,
            checkout: &self.checkout,
            packages: &packages,
            timeout: Duration::from_secs(seconds),
        };
        // The copy comes first, ahead of an editable install that points at the checkout.
        let mut path = OsString::from(dir.join("src"));
        path.push(":");
        path.push(&dir);
        let extra = [("PYTHONPATH", path)];
        let (code, output) = self
            .sandbox
            .run(&limits, &dir, &program, &args, &extra)
            .map_err(|e| match e.kind() {
                io::ErrorKind::TimedOut => "The tests took too long.",
                io::ErrorKind::InvalidData => "The tests printed too much or unreadable output.",
                _ => "The tests did not finish normally.",
            })?;
        let written = std::fs::read_to_string(report).ok();
        let output = output.replace(&*dir.to_string_lossy(), ".");
        let results = kind.results(&output, written.as_deref());
        let results = results.unwrap_or_default();
        if code != 0 && results.values().all(Option::is_none) {
            // Something outside the test cases failed, so nothing here counts.
            return Ok(Outcome {
                results: Results::new(),
                output,
            });
        }
        Ok(Outcome { results, output })
    }
}
