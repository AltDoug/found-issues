//! Which project is this, where is its list, and how to ask Git about it.
//! Finding the project starts no process, so a hook costs next to nothing.
use crate::git::git;
use crate::name::me;
use crate::settings::{Home, Settings};
use reader::ledger;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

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

/// Refuse a list that is somewhere else because a link leads out of this folder.
fn stays_in(root: &Path, list: &Path) -> io::Result<()> {
    // Somebody may be replacing the list right now. Windows would name the old
    // file then, in a place for deleted ones. Its folder stays.
    let there = |path: &&Path| path.symlink_metadata().is_ok();
    let place = match list.is_symlink() {
        true => Some(list),
        false => list.ancestors().skip(1).find(there),
    };
    if real(place.unwrap_or(root))?.starts_with(root) {
        return Ok(());
    }
    Err(io::Error::other(
        "the list is behind a link that leads outside this project",
    ))
}

impl Project {
    pub fn find(start: &Path) -> io::Result<Self> {
        let start = real(start)?;
        let Some(root) = checkout(&start) else {
            let list = ledger::in_dir(&start)?;
            let list = list.unwrap_or_else(|| start.join(".found-issues.md"));
            stays_in(&start, &list)?;
            return Ok(Self {
                home: Settings::load(None)?.home(),
                list,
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
                stays_in(root, &list)?;
                return Ok((base.to_owned(), list));
            }
        }
        let list = root.join("docs/found-issues.md");
        stays_in(root, &list)?;
        Ok((root.to_owned(), list))
    }

    /// The same project with another of its lists, as `list_in_git` names it.
    pub fn with_list(&self, name: &str) -> io::Result<Self> {
        let list = self.root.join(name);
        stays_in(&self.root, &list)?;
        let folder = list.parent().unwrap_or(&self.root);
        let docs = folder
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("docs"));
        let base = folder.parent().filter(|_| docs).unwrap_or(folder);
        Ok(Self {
            root: self.root.clone(),
            shared: self.shared.clone(),
            base: base.to_owned(),
            list: list.clone(),
            home: self.home,
        })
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
