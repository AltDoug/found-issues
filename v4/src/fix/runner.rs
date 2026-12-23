//! Run only the caller's approved test suite. This is process hygiene, not a
//! security sandbox: the user must trust both the test suite and the patch.
use super::checks::Format;
use crate::project;
use rustix::fs::{fcntl_setfl, OFlags};
use rustix::process::{kill_process_group, Pid, Signal};
use std::env;
use std::io::{self, Read};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const OUTPUT_LIMIT: u64 = 512 * 1024;
const CLOSING: Duration = Duration::from_secs(3);

pub struct Suite<'a> {
    pub format: Format,
    pub(super) executable: PathBuf,
    pub(super) flags: &'a [String],
    pub(super) targets: &'a [String],
}

impl<'a> Suite<'a> {
    pub fn guard(&self, file: &'a String) -> Option<Self> {
        let ext = match self.format {
            Format::Unittest => ".py",
            Format::Tap => ".bats",
        };
        if !file.ends_with(ext) || file.starts_with('-') || !project::relative(file) {
            return None;
        }
        Some(Self {
            format: self.format,
            executable: self.executable.clone(),
            flags: self.flags,
            targets: std::slice::from_ref(file),
        })
    }

    // unittest converts a file argument to a module name. Reject names
    // that can import another package or a native extension instead.
    pub fn unambiguous_import(dir: &Path, target: &str) -> bool {
        let file = dir.join(target);
        let Some(stem) = file.file_stem().and_then(|s| s.to_str()) else {
            return false;
        };
        if stem == "__init__" || file.with_extension("").is_dir() {
            return false;
        }
        let prefix = format!("{stem}.");
        std::fs::read_dir(file.parent().unwrap()).is_ok_and(|mut entries| {
            entries.all(|e| {
                e.is_ok_and(|e| {
                    let name = e.file_name();
                    let name = name.to_string_lossy();
                    !(name.starts_with(&prefix) && name.ends_with(".so"))
                })
            })
        })
    }

    pub fn parse(args: &'a [String]) -> Option<Self> {
        let (tool, args) = args.split_first()?;
        let path = Path::new(tool);
        let name = path.file_name()?.to_str()?;
        let (format, targets) = match args {
            [b, m, module, verbose, rest @ ..]
                if b == "-B"
                    && m == "-m"
                    && module == "unittest"
                    && verbose == "-v"
                    && (name == "python"
                        || name.strip_prefix("python3").is_some_and(|s| {
                            s.bytes().all(|b| b == b'.' || b.is_ascii_digit())
                        })) =>
            {
                (Format::Unittest, rest)
            }
            [tap, rest @ ..] if name == "bats" && tap == "--tap" => (Format::Tap, rest),
            _ => return None,
        };
        if targets.is_empty()
            || targets
                .iter()
                .any(|s| s.starts_with('-') || !project::relative(s))
        {
            return None;
        }
        let executable = if path.is_absolute() {
            path.to_owned()
        } else if tool == name {
            env::split_paths(&env::var_os("PATH")?)
                .filter(|dir| dir.is_absolute())
                .map(|dir| dir.join(name))
                .find(|p| {
                    p.metadata()
                        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
                })?
        } else {
            return None;
        };
        Some(Self {
            format,
            executable,
            flags: &args[..args.len() - targets.len()],
            targets,
        })
    }

    // Match the physical source too: a committed test module or Bats file
    // can be an alias for an apparently unrelated source file.
    pub fn protect_tests<'s>(
        &self,
        dir: &Path,
        source: &str,
        cases: impl IntoIterator<Item = &'s str>,
    ) -> Result<(), &'static str> {
        let meta = dir
            .join(source)
            .metadata()
            .map_err(|_| "Cannot locate the target.")?;
        let same = |path: &Path| {
            path.metadata()
                .is_ok_and(|m| m.dev() == meta.dev() && m.ino() == meta.ino())
        };
        let overlaps = match self.format {
            Format::Tap => self.targets.iter().any(|name| {
                let file = dir.join(name);
                !file.is_file() || same(&file)
            }),
            Format::Unittest => {
                let module = |name: &str| {
                    let name = name.strip_suffix(".py").unwrap_or(name);
                    let mut file = dir.to_owned();
                    for part in name.split('.') {
                        if !project::relative(part) {
                            return true;
                        }
                        file.push(part);
                        if same(&file.with_extension("py")) || same(&file.join("__init__.py")) {
                            return true;
                        }
                    }
                    false
                };
                self.targets.iter().any(|s| module(s)) || cases.into_iter().any(module)
            }
        };
        if overlaps {
            Err("Use explicit test files and keep the approved tests unchanged.")
        } else {
            Ok(())
        }
    }

    pub fn run(
        &self,
        checkout: &Path,
        dir: &Path,
        timeout: Duration,
        regression: Option<&str>,
        isolate_cache: bool,
    ) -> Result<(i32, String), &'static str> {
        let bin = self
            .executable
            .canonicalize()
            .map_err(|_| "Test runner unavailable.")?;
        if bin.starts_with(checkout) || self.executable.starts_with(checkout) || !bin.is_file() {
            return Err("Choose an installed test runner outside the checkout.");
        }
        let mut cmd = Command::new(&self.executable);
        cmd.args(self.flags);
        if let Some(file) = regression {
            // Keep the approved interpreter and flags. Run the additional
            // file alone, never in the process running the existing controls.
            cmd.arg(file);
        } else {
            cmd.args(self.targets);
        }
        let home = dir.parent().unwrap().join("profile");
        std::fs::create_dir(&home).map_err(|_| "Cannot create the test profile.")?;
        cmd.current_dir(dir)
            .env_clear()
            .env(
                "PATH",
                "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin",
            )
            .env("HOME", &home)
            .env("TMPDIR", &home)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("FOUND_ISSUES_AUTOFIX", "off")
            .env("FOUND_ISSUES_SEGMENT_AUTOSYNC", "off")
            .env("PYTHONNOUSERSITE", "1")
            .env("NO_COLOR", "1")
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .process_group(0);
        // -B permits reads of tracked bytecode. In a clean snapshot without
        // a cache, keep the interpreter's own standard-library cache fast.
        if isolate_cache {
            cmd.env("PYTHONPYCACHEPREFIX", home.join("pycache"));
        }
        let (code, mut output) = execute(cmd, timeout).map_err(|e| match e.kind() {
            io::ErrorKind::TimedOut => "The test suite timed out.",
            io::ErrorKind::InvalidData => "Invalid test output or output above 512 KiB.",
            _ => "The test suite did not finish normally.",
        })?;
        if cfg!(target_os = "macos") && matches!(self.format, Format::Unittest) {
            let prefix = output.len() - python_output(&self.executable, &output).len();
            output.drain(..prefix);
        }
        Ok((code, output))
    }
}

pub(crate) fn execute(mut cmd: Command, timeout: Duration) -> io::Result<(i32, String)> {
    let (mut read, write) = io::pipe()?;
    fcntl_setfl(&read, OFlags::NONBLOCK)?;
    let mut child = cmd.stdout(write.try_clone()?).stderr(write).spawn()?;
    drop(cmd);
    let group = Pid::from_child(&child);
    let result = collect(&mut child, &mut read, timeout);
    // Do not leave helper processes consuming resources on timeout, an
    // oversized report, or a runner that exits without waiting for children.
    let _ = kill_process_group(group, Signal::KILL);
    child.wait()?;
    result
}

fn collect(
    child: &mut Child,
    read: &mut impl Read,
    timeout: Duration,
) -> io::Result<(i32, String)> {
    let start = Instant::now();
    let mut data = Vec::new();
    let mut status = None;
    loop {
        let eof = match read
            .take(OUTPUT_LIMIT + 1 - data.len() as u64)
            .read_to_end(&mut data)
        {
            Ok(_) => true,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => false,
            Err(e) => return Err(e),
        };
        if data.len() as u64 > OUTPUT_LIMIT {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if start.elapsed() > timeout {
            return Err(io::ErrorKind::TimedOut.into());
        }
        if let Some((code, ended)) = status {
            if eof {
                let text = String::from_utf8(data).map_err(|_| io::ErrorKind::InvalidData)?;
                return Ok((code, text));
            }
            // A sandbox ends a moment before the processes inside it. Longer than
            // that means a helper of the tests is still running.
            if Instant::now() > ended + CLOSING {
                return Err(io::Error::other("incomplete report"));
            }
        } else if let Some(exit) = child.try_wait()? {
            let code = exit.code().ok_or_else(|| io::Error::other("interrupted"))?;
            status = Some((code, Instant::now()));
            continue;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

// On macOS the system Python launcher can start xcodebuild before unittest.
// Only accept these exact sandbox diagnostics at the beginning of the stream.
fn python_output<'s>(runner: &Path, mut text: &'s str) -> &'s str {
    if runner != Path::new("/usr/bin/python3") {
        return text;
    }
    while let Some((line, rest)) = text.split_once('\n') {
        if project::apple_cache_warning(line, "python3") {
            text = rest;
            continue;
        }
        let Some((stamp, sender)) = line.split_once(" xcodebuild[") else {
            break;
        };
        let Some((ids, message)) = sender.split_once("] ") else {
            break;
        };
        let Some((pid, tid)) = ids.split_once(':') else {
            break;
        };
        let shape = b"0000-00-00 00:00:00.000";
        if stamp.len() != shape.len()
            || !stamp.bytes().zip(shape).all(|(b, &s)| {
                if s == b'0' {
                    b.is_ascii_digit()
                } else {
                    b == s
                }
            })
            || ![pid, tid]
                .iter()
                .all(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
        {
            break;
        }
        if !matches!(message,
            " DVTFilePathFSEvents: Failed to start fs event stream."
            | "[MT] DVTDeveloperPaths: Failed to get length of DARWIN_USER_CACHE_DIR from confstr(3), error = Error Domain=NSPOSIXErrorDomain Code=5 \"Input/output error\". Using NSCachesDirectory instead."
        ) {
            break;
        }
        text = rest;
    }
    text
}

#[cfg(test)]
mod tests {
    use super::python_output;
    use std::path::Path;

    #[test]
    fn launcher_diagnostics_must_match_and_precede_the_suite() {
        let apple = Path::new("/usr/bin/python3");
        let denied = "python3: error: couldn't create cache file '/var/folders/test/T/xcrun_db-abc123AB' (errno=Operation not permitted)\n";
        assert_eq!(python_output(apple, &format!("{denied}suite")), "suite");
        for unexpected in [
            denied.replace("xcrun_db-", "other-"),
            denied.replace("abc123AB", "abc/other"),
            denied.replace("python3:", "git:"),
            denied.replace("not permitted", "failed"),
        ] {
            assert_eq!(python_output(apple, &unexpected), unexpected);
        }
        let events = "2026-12-21 11:23:02.634 xcodebuild[46853:263923326]  DVTFilePathFSEvents: Failed to start fs event stream.\n";
        let cache = "2026-12-21 11:23:02.809 xcodebuild[46853:263923300] [MT] DVTDeveloperPaths: Failed to get length of DARWIN_USER_CACHE_DIR from confstr(3), error = Error Domain=NSPOSIXErrorDomain Code=5 \"Input/output error\". Using NSCachesDirectory instead.\n";
        let both = format!("{events}{cache}suite");
        assert_eq!(
            python_output(apple, &format!("{denied}{events}{denied}{cache}suite")),
            "suite"
        );
        assert_eq!(python_output(apple, &both), "suite");
        assert_eq!(python_output(apple, &format!("{cache}suite")), "suite");
        assert_eq!(python_output(Path::new("/opt/bin/python3"), &both), both);
        for raw in [
            format!("suite\n{events}"),
            events.replace("stream.", "stream. error"),
            events.replace("xcodebuild", "unittest"),
            events.replace("46853", ""),
            events.replace("2026", "FAIL"),
        ] {
            assert_eq!(python_output(apple, &raw), raw);
        }
        assert_eq!(
            python_output(apple, &format!("{events}error\nsuite")),
            "error\nsuite"
        );
    }
}
