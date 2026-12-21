//! One approved test absent from the commit. Freeze it before any runner
//! starts. It lives only in the regression copy and cannot supply a control.
use super::{checks::Format, snapshot, Request, Workspace};
use crate::{project, storage};
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

// Keep approval tied to the chosen installation across both commands.
// Also notice a runner replaced or retargeted between test invocations.
#[derive(serde::Serialize, PartialEq)]
struct Runner {
    path: PathBuf,
    file: (u64, u64, u64),
    modified: (i64, i64),
    changed: (i64, i64),
}

impl Runner {
    fn read(executable: &Path) -> io::Result<Self> {
        let path = executable.canonicalize()?;
        let m = path.metadata()?;
        Ok(Self {
            path,
            file: (m.dev(), m.ino(), m.size()),
            modified: (m.mtime(), m.mtime_nsec()),
            changed: (m.ctime(), m.ctime_nsec()),
        })
    }
}

pub struct Regression {
    pub file: &'static str,
    inputs: String,
    source: PathBuf,
    content: String,
    runner: Runner,
}

impl Regression {
    pub fn load(
        request: &Request<'_>,
        path: &Path,
        checkout: &Path,
        workspace: &Workspace,
    ) -> io::Result<Self> {
        let file = match request.suite.format {
            Format::Unittest if request.case.starts_with("test_fi_regression.") => {
                "test_fi_regression.py"
            }
            Format::Tap => "fi-regression.bats",
            _ => return Err(io::ErrorKind::InvalidInput.into()),
        };
        let content = snapshot::external_input(path, checkout, true)?;
        if path.extension() != Path::new(file).extension()
            || content.trim().is_empty()
            || content.contains(project::unsafe_character)
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // Identify the approved probe inputs. The edit comes later, and
        // the original failure must still reproduce before trying it.
        let runner = Runner::read(&request.suite.executable)?;
        let key = serde_json::to_vec(&(
            "regression-v1",
            request.ticket,
            request.case,
            request.expect,
            request.timeout.as_secs(),
            &request.suite.executable,
            &runner,
            request.suite.flags,
            request.suite.targets,
            file,
            &content,
        ))?;
        // Keep proofs without --scratch compatible. When requested, bind
        // the actual private folder even if an ancestor is later redirected.
        let inputs = project::fingerprint(checkout, |input| {
            input.write_all(&key)?;
            if request.scratch.is_some() {
                let info = workspace.handle.metadata()?;
                input.write_all(&serde_json::to_vec(&(
                    &workspace.path,
                    info.dev(),
                    info.ino(),
                ))?)?;
            }
            Ok(())
        })?;
        Ok(Self {
            file,
            inputs,
            source: path.to_owned(),
            content,
            runner,
        })
    }

    // Validate the known inputs before any test. Compare the discovered
    // names after reproducing, before running the proposed change.
    pub fn accepts(&self, proof: &str) -> bool {
        proof.split_once('.').is_some_and(|(inputs, names)| {
            inputs == self.inputs
                && names.len() == inputs.len()
                && names.bytes().all(|b| b.is_ascii_hexdigit())
        })
    }

    pub fn proof(&self, checkout: &Path, cases: &[String]) -> io::Result<String> {
        let bytes = serde_json::to_vec(cases)?;
        let names = project::fingerprint(checkout, |input| input.write_all(&bytes))?;
        Ok(format!("{}.{names}", self.inputs))
    }

    pub fn check_inputs(&self, checkout: &Path, executable: &Path) -> Result<(), &'static str> {
        if !Runner::read(executable).is_ok_and(|r| r == self.runner) {
            return Err("The approved runner changed. Review the test command again.");
        }
        if snapshot::external_input(&self.source, checkout, true).is_ok_and(|s| s == self.content) {
            Ok(())
        } else {
            Err("The approved regression file changed. Stop and review the test again.")
        }
    }

    pub fn check_slot(&self, dir: &Path) -> io::Result<()> {
        // A same-name package or extension can take priority over the .py
        // file. Reject an ambiguous import even on case-insensitive hosts.
        for entry in fs::read_dir(dir)? {
            let name = entry?.file_name().to_string_lossy().to_ascii_lowercase();
            if name == self.file
                || (self.file.ends_with(".py")
                    && (name == "test_fi_regression"
                        || name == "test_fi_regression.pyc"
                        || (name.starts_with("test_fi_regression.") && name.ends_with(".so"))))
            {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
        }
        Ok(())
    }

    pub fn stage(&self, dir: &Path) -> io::Result<()> {
        snapshot::write(&dir.join(self.file), 0o600, self.content.as_bytes())
    }

    pub fn unchanged(&self, dir: &Path) -> io::Result<bool> {
        let file = storage::open(dir, &dir.join(self.file), storage::Access::Read)?;
        Ok(file.metadata()?.mode() & 0o777 == 0o600
            && storage::contents(&file, 65536)? == self.content)
    }
}
