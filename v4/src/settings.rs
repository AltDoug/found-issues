//! The user's choices. One file for all projects and one per clone, which wins.
//! Neither is part of a project's files, so a download can't switch anything on.
use crate::{invalid, store};
use serde_json::{Map, Value};
use std::env;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Home {
    Project,
    Private,
    Off,
}

impl Home {
    fn known(word: &str) -> Option<Self> {
        match word {
            "project" => Some(Self::Project),
            "private" => Some(Self::Private),
            "off" => Some(Self::Off),
            _ => None,
        }
    }

    pub fn meaning(self) -> &'static str {
        match self {
            Self::Project => "in the project",
            Self::Private => "private, in this clone's Git folder and never in a commit",
            Self::Off => "off",
        }
    }
}

pub struct Settings {
    own: Map<String, Value>,
    all: Map<String, Value>,
}

fn everywhere() -> io::Result<PathBuf> {
    let folder = |name| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let base = if cfg!(windows) {
        folder("APPDATA")
    } else {
        folder("XDG_CONFIG_HOME").or_else(|| folder("HOME").map(|home| home.join(".config")))
    };
    let base = base.ok_or_else(|| io::Error::other("no folder for settings, HOME is not set"))?;
    Ok(base.join("found-issues/settings.json"))
}

fn own(shared: &Path) -> PathBuf {
    shared.join("found-issues/settings.json")
}

fn parse(path: &Path, text: &str) -> io::Result<Map<String, Value>> {
    if text.trim().is_empty() {
        return Ok(Map::new());
    }
    serde_json::from_str(text).map_err(|e| io::Error::other(format!("{}: {e}", path.display())))
}

impl Settings {
    /// A damaged file is an error. Guessing could publish a private list.
    pub fn load(shared: Option<&Path>) -> io::Result<Self> {
        let read = |path: PathBuf| parse(&path, &store::read(&path)?);
        Ok(Self {
            all: everywhere().map_or_else(|_| Ok(Map::new()), read)?,
            own: shared.map_or_else(|| Ok(Map::new()), |dir| read(own(dir)))?,
        })
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.own.get(key).or_else(|| self.all.get(key))?.as_str()
    }

    pub fn home(&self) -> Home {
        self.get("list")
            .and_then(Home::known)
            .unwrap_or(Home::Project)
    }

    /// Whether this project has its own choice.
    pub fn is_own(&self, key: &str) -> bool {
        self.own.contains_key(key)
    }
}

/// `default` forgets the choice. Without a clone it is saved for all projects.
pub fn save(shared: Option<&Path>, key: &str, value: &str) -> io::Result<()> {
    let known = match key {
        "list" => value == "default" || Home::known(value).is_some(),
        _ => false,
    };
    if !known {
        return Err(invalid());
    }
    let path = match shared {
        Some(shared) => own(shared),
        None => everywhere()?,
    };
    store::update(&path, "", |old| {
        let mut all = parse(&path, old)?;
        match value {
            "default" => all.remove(key),
            _ => all.insert(key.to_owned(), value.into()),
        };
        Ok((serde_json::to_string_pretty(&all)? + "\n", ()))
    })
}
