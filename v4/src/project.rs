//! Which project is this, where is its list, and how to ask Git about it.
//! Finding the project starts no process, so a hook costs next to nothing.
use crate::name::me;
use crate::settings::{Home, Settings};
use reader::ledger;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

pub struct Project {
    /// The checkout, or the folder itself without Git.
    pub root: PathBuf,
    /// The Git folder that all worktrees of the clone share.
    pub shared: Option<PathBuf>,
    /// Paths in the list start here.
    pub base: PathBuf,
    /// The list. It may not exist yet.
    pub list: PathBuf,
    pub home: Home,
}

/// Windows returns `\\?\C:\...`, which Git and people don't expect.
pub fn real(path: &Path) -> io::Result<PathBuf> {
    let real = path.canonicalize()?;
    let plain = real
        .to_str()
        .and_then(|s| s.strip_prefix(r"\\?\"))
        .filter(|s| s.as_bytes().get(1) == Some(&b':'));
    Ok(plain.map(PathBuf::from).unwrap_or(real))
}

fn checkout(dir: &Path) -> Option<&Path> {
    dir.ancestors()
        .find(|dir| dir.join(".git").symlink_metadata().is_ok())
}

/// A linked worktree has a `.git` file that points to its own folder, and that
/// folder names the shared one.
fn shared(root: &Path) -> io::Result<PathBuf> {
    let git = root.join(".git");
    let own = if git.is_dir() {
        git
    } else {
        let text = fs::read_to_string(&git)?;
        let target = text.trim().strip_prefix("gitdir: ");
        root.join(target.ok_or_else(|| io::Error::other("unknown kind of Git checkout"))?)
    };
    match fs::read_to_string(own.join("commondir")) {
        Ok(common) => real(&own.join(common.trim())),
        Err(_) => real(&own),
    }
}

impl Project {
    pub fn find(start: &Path) -> io::Result<Self> {
        let start = real(start)?;
        let Some(root) = checkout(&start) else {
            let list = ledger::in_dir(&start)?;
            return Ok(Self {
                home: Settings::load(None)?.home(),
                list: list.unwrap_or_else(|| start.join(".found-issues.md")),
                base: start.clone(),
                root: start,
                shared: None,
            });
        };
        let shared = shared(root)?;
        let home = Settings::load(Some(&shared))?.home();
        let (base, list) = match home {
            Home::Private => (root.to_owned(), Self::private_list(&shared)),
            _ => Self::project_list(&start, root)?,
        };
        Ok(Self {
            root: root.to_owned(),
            shared: Some(shared),
            base,
            list,
            home,
        })
    }

    pub fn private_list(shared: &Path) -> PathBuf {
        shared.join("found-issues/list.md")
    }

    /// A part of a large project can have its own list. The nearest one counts.
    pub fn project_list(start: &Path, root: &Path) -> io::Result<(PathBuf, PathBuf)> {
        for base in start.ancestors().take_while(|dir| dir.starts_with(root)) {
            if let Some(list) = ledger::in_dir(base)? {
                if !real(&list)?.starts_with(root) {
                    return Err(io::Error::other(
                        "the list is a link to a file outside this project",
                    ));
                }
                return Ok((base.to_owned(), list));
            }
        }
        Ok((root.to_owned(), root.join("docs/found-issues.md")))
    }

    pub fn exists(&self) -> bool {
        self.list.is_file()
    }

    /// Off, or a checkout that is meant for reading only.
    pub fn quiet(&self) -> bool {
        let asked = env::var("FOUND_ISSUES_READONLY").is_ok_and(|v| {
            !matches!(
                v.to_ascii_lowercase().as_str(),
                "" | "0" | "false" | "no" | "off"
            )
        });
        let flag = || {
            let args = ["config", "--type=bool", "--get", "found-issues.readonly"];
            self.shared.is_some() && git(&self.root, &args).is_ok_and(|out| out == "true")
        };
        self.home == Home::Off || asked || flag()
    }

    pub fn writable(&self) -> io::Result<()> {
        if self.home == Home::Off {
            return Err(io::Error::other(format!(
                "Found Issues is off in this project. Change it: {} settings list project",
                me()
            )));
        }
        if self.quiet() {
            return Err(io::Error::other("this checkout is marked as read-only"));
        }
        Ok(())
    }

    /// The list as Git knows it, for `git show BRANCH:PATH`.
    pub fn list_in_git(&self) -> Option<String> {
        let path = self.list.strip_prefix(&self.root).ok()?;
        (self.home == Home::Project && self.shared.is_some()).then(|| slashes(path))
    }

    pub fn branch(&self) -> Option<String> {
        self.shared.as_ref()?;
        let args = ["symbolic-ref", "--quiet", "--short", "HEAD"];
        git(&self.root, &args).ok().filter(|name| !name.is_empty())
    }
}

pub fn slashes(path: &Path) -> String {
    let path = path.to_string_lossy();
    if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path.into_owned()
    }
}

// Inside some macOS sandboxes /usr/bin/git starts xcodebuild on every call,
// because it can't remember the selected tools. Use the tool behind it if the
// standard one is selected. Respect another PATH and other overrides.
#[cfg(target_os = "macos")]
fn program() -> &'static str {
    fn selected() -> Option<&'static str> {
        let changed = ["DEVELOPER_DIR", "TOOLCHAINS", "SDKROOT", "GIT_EXEC_PATH"];
        if changed.iter().any(|name| env::var_os(name).is_some()) {
            return None;
        }
        let path = env::var_os("PATH")?;
        let first = env::split_paths(&path).find(|dir| dir.join("git").symlink_metadata().is_ok());
        if first? != Path::new("/usr/bin") {
            return None;
        }
        let link = fs::read_link("/var/db/xcode_select_link").ok()?;
        [
            "/Applications/Xcode.app/Contents/Developer",
            "/Library/Developer/CommandLineTools",
        ]
        .into_iter()
        .zip([
            "/Applications/Xcode.app/Contents/Developer/usr/bin/git",
            "/Library/Developer/CommandLineTools/usr/bin/git",
        ])
        .find(|(folder, git)| link == Path::new(folder) && Path::new(git).is_file())
        .map(|(_, git)| git)
    }
    static PROGRAM: std::sync::LazyLock<&str> =
        std::sync::LazyLock::new(|| selected().unwrap_or("git"));
    *PROGRAM
}

#[cfg(not(target_os = "macos"))]
fn program() -> &'static str {
    "git"
}

fn answer(dir: &Path, args: &[&str]) -> io::Result<Output> {
    let mut command = Command::new(program());
    // Nothing from a Git command that may have started us.
    for name in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_NAMESPACE",
        "GIT_PREFIX",
    ] {
        command.env_remove(name);
    }
    command
        .current_dir(dir)
        .args(["--no-optional-locks", "--literal-pathspecs"])
        .args(["-c", "core.fsmonitor=false", "-c", "core.quotePath=false"])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .stdin(Stdio::null())
        .output()
}

fn failed(out: &Output) -> io::Error {
    let why = String::from_utf8_lossy(&out.stderr);
    io::Error::other(format!("git: {}", why.trim()))
}

/// Run Git in this folder and return what it printed. No network, no questions.
pub fn git(dir: &Path, args: &[&str]) -> io::Result<String> {
    let out = answer(dir, args)?;
    if !out.status.success() {
        return Err(failed(&out));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(text.trim_end().to_owned())
}

/// A question that Git answers with its exit code. Trouble is not a no.
pub fn git_finds(dir: &Path, args: &[&str]) -> io::Result<bool> {
    let out = answer(dir, args)?;
    match out.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(failed(&out)),
    }
}
