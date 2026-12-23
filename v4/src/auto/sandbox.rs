//! Run a command without network, home folder or any write outside one private folder.
//! macOS ships sandbox-exec. Linux needs bubblewrap. Without either, nothing runs.
use crate::fix::runner;
use rustix::process::{kill_process, Pid, Signal};
use std::env;
use std::ffi::OsString;
use std::io;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// Apple's launchers in /usr/bin start xcodebuild on every call inside a sandbox.
/// The real tools come first when nothing else is installed.
const TOOLS: &str = "/opt/homebrew/bin:/usr/local/bin:/Library/Developer/CommandLineTools/usr/bin:/Applications/Xcode.app/Contents/Developer/usr/bin:/usr/bin:/bin:/usr/sbin:/sbin";
const PROFILE: &str = include_str!("seatbelt.sb");
/// Standard input stays open as long as this program lives. When it ends for any
/// reason, the tests end too. Bubblewrap has its own switch for that. The extra
/// parentheses keep the watcher out of the way of tests that wait for their children.
const GUARD: &str = "ulimit -t \"$1\"; shift
( { cat; kill -9 0; } <&0 >/dev/null 2>&1 & )
exec \"$@\" </dev/null";
/// Installed toolchains under the home folder. None of them holds a sign-in.
const TOOLCHAINS: [&str; 10] = [
    ".local/share/uv/python",
    ".local/share/mise/installs",
    ".pyenv/versions",
    ".rustup/toolchains",
    ".cargo/bin",
    ".nvm/versions",
    ".volta/tools",
    ".bun/bin",
    ".asdf/installs",
    "Library/Python",
];

pub enum Sandbox {
    Seatbelt,
    Bubblewrap(PathBuf),
}

pub struct Limits<'a> {
    /// The only writable folder. It holds the copy of the project.
    pub scratch: &'a Path,
    pub checkout: &'a Path,
    /// Installed packages inside the checkout, readable but never writable.
    pub packages: &'a [PathBuf],
    pub timeout: Duration,
}

fn home() -> io::Result<PathBuf> {
    env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| io::Error::other("HOME is not set"))?
        .canonicalize()
}

pub fn tool(name: &str) -> Option<PathBuf> {
    env::split_paths(TOOLS)
        .map(|dir| dir.join(name))
        .find(|p| p.is_file())
}

impl Sandbox {
    /// The sandbox of this system, after it proved that it starts here.
    pub fn find(scratch: &Path, checkout: &Path) -> Result<Self, &'static str> {
        let (found, missing) = if cfg!(target_os = "macos") {
            (
                Path::new("/usr/bin/sandbox-exec")
                    .is_file()
                    .then_some(Self::Seatbelt),
                "This Mac has no sandbox-exec, so tests cannot run safely.",
            )
        } else {
            (
                tool("bwrap").map(Self::Bubblewrap),
                "Install bubblewrap (bwrap) so that tests can run in a sandbox.",
            )
        };
        let sandbox = found.ok_or(missing)?;
        let limits = Limits {
            scratch,
            checkout,
            packages: &[],
            timeout: Duration::from_secs(10),
        };
        let probe = sandbox.run(
            &limits,
            scratch,
            Path::new("/bin/sh"),
            &["-c".into(), "echo ok".into()],
            &[],
        );
        match probe {
            Ok((0, text)) if text == "ok\n" => Ok(sandbox),
            _ => Err("The system sandbox does not start here. Run this outside another sandbox."),
        }
    }

    fn command(&self, limits: &Limits) -> io::Result<Command> {
        let home = home()?;
        let open: Vec<PathBuf> = TOOLCHAINS
            .iter()
            .map(|dir| home.join(dir))
            .filter(|p| p.is_dir())
            .chain(limits.packages.iter().cloned())
            .collect();
        match self {
            Self::Seatbelt => {
                let mut rules = PROFILE.to_owned();
                let mut cmd = Command::new("/bin/sh");
                let seconds = (limits.timeout.as_secs() + 30).to_string();
                cmd.args(["-c", GUARD, "sh", &seconds, "/usr/bin/sandbox-exec"]);
                cmd.stdin(Stdio::piped());
                let mut param = |name: &str, path: &Path| {
                    let mut value = OsString::from(format!("{name}="));
                    value.push(path);
                    cmd.arg("-D").arg(value);
                };
                param("HOME", &home);
                param("CHECKOUT", limits.checkout);
                param("SCRATCH", limits.scratch);
                for (i, path) in open.iter().enumerate() {
                    param(&format!("OPEN{i}"), path);
                    rules.push_str(&format!(
                        "(allow file-read* (subpath (param \"OPEN{i}\")))\n"
                    ));
                }
                rules.push_str("(allow file-read* file-write* (subpath (param \"SCRATCH\")))\n");
                cmd.arg("-p").arg(rules);
                Ok(cmd)
            }
            Self::Bubblewrap(program) => {
                let mut cmd = Command::new(program);
                cmd.stdin(Stdio::null());
                cmd.args([
                    "--unshare-all",
                    "--die-with-parent",
                    "--new-session",
                    "--cap-drop",
                    "ALL",
                ]);
                cmd.args(["--ro-bind", "/", "/", "--dev", "/dev", "--proc", "/proc"]);
                // Hide sign-ins, other temporary files and the sockets of local services.
                for dir in ["tmp", "var/tmp", "run", "mnt", "media", "home", "root"] {
                    let dir = Path::new("/").join(dir);
                    if dir.is_dir() && !dir.is_symlink() {
                        cmd.arg("--tmpfs").arg(dir);
                    }
                }
                for dir in [home.as_path(), limits.checkout] {
                    cmd.arg("--tmpfs").arg(dir);
                }
                for path in &open {
                    cmd.arg("--ro-bind").arg(path).arg(path);
                }
                cmd.arg("--bind").arg(limits.scratch).arg(limits.scratch);
                Ok(cmd)
            }
        }
    }

    pub fn run(
        &self,
        limits: &Limits,
        dir: &Path,
        program: &Path,
        args: &[String],
        extra: &[(&str, OsString)],
    ) -> io::Result<(i32, String)> {
        let mut cmd = self.command(limits)?;
        if let Self::Bubblewrap(_) = self {
            cmd.arg("--chdir").arg(dir).arg("--");
        }
        cmd.arg(program)
            .args(args)
            .current_dir(dir)
            .env_clear()
            .env("PATH", TOOLS)
            .env("HOME", limits.scratch.join("profile"))
            .env("TMPDIR", limits.scratch.join("profile"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("FOUND_ISSUES_AUTOFIX", "off")
            .env("FOUND_ISSUES_SEGMENT_AUTOSYNC", "off")
            .env("PYTHONNOUSERSITE", "1")
            .env("NO_COLOR", "1")
            .env("LC_ALL", "C.UTF-8")
            .envs(extra.iter().map(|(k, v)| (k, v)))
            .process_group(0);
        runner::execute(cmd, limits.timeout)
    }

    /// End processes that left their group and still name one of our private copies.
    /// Bubblewrap ends everything by itself.
    pub fn sweep(&self, prefix: &str) {
        let Self::Seatbelt = self else { return };
        let mut list = Command::new("/bin/ps");
        let list = list.args(["-axwwE", "-o", "pid=,command="]).output();
        let Ok(list) = list else { return };
        let text = String::from_utf8_lossy(&list.stdout);
        for line in text.lines().filter(|s| s.contains(prefix)) {
            let pid = line.split_whitespace().next().and_then(|n| n.parse().ok());
            if let Some(pid) = pid.and_then(Pid::from_raw) {
                let _ = kill_process(pid, Signal::KILL);
            }
        }
    }
}
