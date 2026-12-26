//! The user's choices. One file for all projects and one per clone, which wins.
//! Neither is part of a project's files, so a download can't switch anything on.
use crate::name::{self, me};
use crate::store;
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

/// Which model a helper agent gets. "Opus" means nothing on Codex, so each
/// host has its own choice.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Host {
    Claude,
    Codex,
    Antigravity,
}

pub fn host() -> Host {
    let has = |name| env::var_os(name).is_some();
    let claude = has("CLAUDECODE") || has("CLAUDE_CODE_ENTRYPOINT");
    let codex = has("CODEX_THREAD_ID") || has("CODEX_SANDBOX") || has("CODEX_CI");
    // An agent that starts another one passes its variables on. Then the place of
    // this copy tells them apart.
    let other = (claude || codex) && name::from_a_cache();
    if has("ANTIGRAVITY_AGENT") && !other {
        Host::Antigravity
    } else if claude {
        Host::Claude
    } else if codex || name::in_a_skill() {
        // The second is the edition for the directory of ChatGPT and Codex.
        Host::Codex
    } else {
        Host::Claude
    }
}

/// A run without a person or an open session, as far as the host shows it.
pub fn unattended() -> bool {
    let is = |name: &str| env::var(name).unwrap_or_default();
    is("CLAUDE_CODE_ENTRYPOINT") == "sdk-cli" || !matches!(&*is("CI"), "" | "0" | "false")
}

/// Name, values, name for people, and what it does.
const ALL: [[&str; 4]; 7] = [
    [
        "auto-fix",
        "on|off",
        "Auto-fix",
        "New issues that need no choice are fixed in the background",
    ],
    [
        "auto-merge",
        "on|off",
        "Auto-merge",
        "A pull request merges itself after the check agent and GitHub's checks passed",
    ],
    [
        "fix-model",
        "auto|MODEL [EFFORT]",
        "Model for fixes",
        "The agent that solves an issue",
    ],
    [
        "check-model",
        "auto|MODEL [EFFORT]",
        "Model for checks",
        "The agent that tries to break the result",
    ],
    [
        "daily-limit",
        "NUMBER|off",
        "Daily limit",
        "Automatic fixes per project and day, off for no limit",
    ],
    [
        "wait-for-me",
        "'folder/ file.md'",
        "Always wait for me",
        "Changes there never merge by themselves",
    ],
    [
        "list",
        "project|private|off",
        "List",
        "Where the list lives, or no list and no notes",
    ],
];

pub fn help() -> String {
    let lines = ALL.map(|[name, values, _, about]| format!("  {name} {values}\n      {about}"));
    format!(
        "Change it: {} settings NAME VALUE. The value default goes back to the usual one.\nWith --everywhere it counts for all projects without a choice of their own.\n{}",
        me(),
        lines.join("\n")
    )
}

const FAMILIES: [&str; 4] = ["haiku", "sonnet", "opus", "fable"];
/// What Antigravity takes besides the names of models. The first is the model of
/// the session.
pub const SHORT: [&str; 4] = ["inherit", "flash_lite", "flash", "pro"];
const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

pub struct Settings {
    own: Map<String, Value>,
    all: Map<String, Value>,
}

pub fn everywhere() -> io::Result<PathBuf> {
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

/// The key in the file. Models are kept apart for each host.
fn key(name: &str) -> String {
    match (name, host()) {
        ("fix-model" | "check-model", Host::Codex) => format!("{name} on codex"),
        ("fix-model" | "check-model", Host::Antigravity) => format!("{name} on antigravity"),
        _ => name.to_owned(),
    }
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

    /// A value that somebody wrote into the file by hand counts only if it
    /// could have been set here.
    fn get(&self, name: &str) -> Option<&str> {
        let key = key(name);
        let value = self.own.get(&key).or_else(|| self.all.get(&key))?;
        value.as_str().filter(|value| known(name, value))
    }

    pub fn home(&self) -> Home {
        self.get("list")
            .and_then(Home::known)
            .unwrap_or(Home::Project)
    }

    pub fn on(&self, name: &str) -> bool {
        self.get(name) == Some("on")
    }

    /// Automatic fixes per day. None is no limit.
    pub fn daily(&self) -> Option<usize> {
        match self.get("daily-limit") {
            Some("off") => None,
            chosen => Some(chosen.and_then(|n| n.parse().ok()).unwrap_or(3)),
        }
    }

    /// Paths that always wait for a person, on top of the built-in ones.
    pub fn waits(&self) -> Vec<String> {
        let all = self.get("wait-for-me").unwrap_or_default();
        all.split_whitespace().map(str::to_lowercase).collect()
    }

    /// The model and effort that the user chose, if any.
    pub fn model(&self, name: &str) -> Option<(&str, Option<&str>)> {
        let value = self.get(name).filter(|value| *value != "auto")?;
        Some(match value.split_once(' ') {
            Some((model, effort)) => (model, Some(effort)),
            None => (value, None),
        })
    }

    pub fn describe(&self, list: &str) -> String {
        let usual = |name: &str| match (name, host()) {
            ("fix-model", Host::Claude) => "auto (now Sonnet with medium effort)",
            ("check-model", Host::Claude) => "auto (now Opus with high effort)",
            ("fix-model", Host::Antigravity) => "auto (now Gemini Neon with medium effort)",
            ("check-model", Host::Antigravity) => "auto (now Gemini Helium with xhigh effort)",
            ("fix-model" | "check-model", _) => "auto (the model you use for subagents)",
            ("daily-limit", _) => "3",
            ("wait-for-me", _) => "nothing more than usual",
            _ => "off",
        };
        let lines = ALL.map(|[name, _, title, _]| {
            let value = match name {
                "list" => list,
                _ => match self.get(name) {
                    None | Some("auto") => usual(name),
                    Some(value) => value,
                },
            };
            let own = match self.own.contains_key(&key(name)) {
                true => ", chosen for this project",
                false => "",
            };
            format!("{title}: {value}{own}")
        });
        lines.join("\n")
    }
}

fn known(name: &str, value: &str) -> bool {
    match name {
        "list" => Home::known(value).is_some(),
        "auto-fix" | "auto-merge" => matches!(value, "on" | "off"),
        "daily-limit" => value == "off" || value.parse().is_ok_and(|n: usize| n > 0),
        "wait-for-me" => !value.trim().is_empty(),
        "fix-model" | "check-model" => {
            let (model, effort) = value.split_once(' ').unwrap_or((value, ""));
            let plain = |s: &str| {
                !s.is_empty()
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b))
            };
            value == "auto"
                || (match host() {
                    Host::Claude => FAMILIES.contains(&model),
                    Host::Codex => plain(model),
                    Host::Antigravity if SHORT.contains(&model) => effort.is_empty(),
                    // Its models have one word and always an effort, as in `Gemini Neon (Medium)`.
                    Host::Antigravity => {
                        plain(model)
                            && model != "auto"
                            && !EFFORTS.contains(&model)
                            && model.bytes().all(|b| b.is_ascii_alphabetic())
                            && effort != "max"
                    }
                } && (effort.is_empty() || EFFORTS.contains(&effort)))
        }
        _ => false,
    }
}

/// `default` forgets the choice. Without a clone it is saved for all projects.
pub fn save(shared: Option<&Path>, name: &str, value: &str) -> io::Result<()> {
    let value = match (name, host()) {
        // Paths, and names that only the host knows.
        ("wait-for-me", _) | (_, Host::Codex) => value.trim().to_owned(),
        _ => value.trim().to_lowercase(),
    };
    let value = value.as_str();
    let is_name = ALL.iter().any(|[known, ..]| *known == name);
    if !(known(name, value) || (value == "default" && is_name)) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("no such setting or value: {name} {value}\n{}", help()),
        ));
    }
    let path = match shared {
        Some(shared) => own(shared),
        None => everywhere()?,
    };
    store::update(&path, "", |old| {
        let mut all = parse(&path, old)?;
        let key = key(name);
        match value {
            "default" => all.remove(&key),
            _ => all.insert(key, value.into()),
        };
        Ok((serde_json::to_string_pretty(&all)? + "\n", ()))
    })
}
