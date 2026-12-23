//! The user's agreement for one clone, one destination and one set of models.
//! It is never inherited from 3.x, from a versioned file or by another clone.
use super::host::Provider;
use crate::{project, upgrade};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const KEY: &str = "found-issues.v4autofix";
const DAILY: usize = 3;
pub const OFF: &str =
    "Automatic fixes are off in this clone. Ask the user first, then see `autofix on`.";

pub const LEGACY: &str =
    "3.x still fixes and merges in this repo. Turn it off first with 3.x: found-issues autofix off";

pub struct Choice {
    pub provider: Provider,
    pub editor: String,
    pub critic: String,
    pub daily: usize,
    /// GitHub owner and repository.
    pub slug: String,
    id: String,
}

/// A running job asks again before every request and before it publishes.
pub struct Stop {
    root: PathBuf,
    id: String,
    seen: Mutex<Instant>,
}

impl Stop {
    fn last(&self) -> std::sync::MutexGuard<'_, Instant> {
        self.seen.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A quick look while tests run.
    pub fn check(&self) -> Result<(), String> {
        if self.last().elapsed() < Duration::from_secs(1) {
            return Ok(());
        }
        self.unless(saved(&self.root, KEY).ok().flatten().as_ref() == Some(&self.id))
    }

    /// Read everything again, the destination included.
    pub fn now(&self) -> Result<(), String> {
        let choice = Choice::load(&self.root).ok().flatten();
        self.unless(choice.is_some_and(|c| c.id == self.id))
    }

    fn unless(&self, same: bool) -> Result<(), String> {
        if !same {
            return Err("Stopped. Automatic fixes were switched off or changed.".into());
        }
        *self.last() = Instant::now();
        Ok(())
    }
}

fn saved(root: &Path, key: &str) -> io::Result<Option<String>> {
    upgrade::one(root, &["config", "--local", "--get-all", key], true)
}

fn save(root: &Path, key: &str, value: Option<&str>) -> io::Result<()> {
    let result = match value {
        Some(value) => project::command(root, &["config", "--local", key, value]).output()?,
        None => project::command(root, &["config", "--local", "--unset-all", key]).output()?,
    };
    // Code 5 means that there was nothing to remove.
    if result.status.success() || (value.is_none() && result.status.code() == Some(5)) {
        Ok(())
    } else {
        Err(io::Error::other("could not save the choice in this clone"))
    }
}

/// A model name goes to the host's command line and into the pull request.
fn model(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-[]".contains(&b))
}

impl Choice {
    fn new(
        root: &Path,
        provider: Provider,
        editor: String,
        critic: String,
        daily: usize,
    ) -> io::Result<Self> {
        if !model(&editor) || !model(&critic) || !(1..=20).contains(&daily) {
            return Err(crate::invalid());
        }
        if project::read_only(root)? {
            return Err(io::Error::other("this checkout is read-only"));
        }
        let (slug, scope) = upgrade::destination(root)?;
        let bytes = serde_json::to_vec(&(
            "autofix-v1",
            scope,
            provider.name(),
            &editor,
            &critic,
            daily,
        ))?;
        let id = project::fingerprint(root, |input| input.write_all(&bytes))?;
        Ok(Self {
            provider,
            editor,
            critic,
            daily,
            slug,
            id,
        })
    }

    /// The saved choice. `None` when it is off or no longer matches this clone.
    pub fn load(root: &Path) -> io::Result<Option<Self>> {
        let Some(id) = saved(root, KEY)? else {
            return Ok(None);
        };
        let value = |name: &str| saved(root, &format!("{KEY}-{name}"));
        let provider = value("provider")?.as_deref().and_then(Provider::parse);
        let daily = value("daily")?.and_then(|n| n.parse().ok());
        let (Some(provider), Some(editor), Some(critic), Some(daily)) =
            (provider, value("editor")?, value("critic")?, daily)
        else {
            return Ok(None);
        };
        let choice = Self::new(root, provider, editor, critic, daily)?;
        Ok((choice.id == id).then_some(choice))
    }

    pub fn stop(&self, root: &Path) -> Stop {
        Stop {
            root: root.to_owned(),
            id: self.id.clone(),
            seen: Mutex::new(Instant::now()),
        }
    }

    fn terms(&self, mut out: impl Write) -> io::Result<()> {
        writeln!(
            out,
            "Automatic fixes for {} in this clone.

- One issue at a time, only when someone starts a run. Up to {} a day.
- Sends the report, parts of the cited file, parts of related test files and
  their helpers, and test output to {}, through your {} sign-in.
  {} edits. {} writes the tests and reviews. Usually 3 to 8
  requests for one issue, never more than 14. They count toward your plan.
- Runs the project's tests in a sandbox. They cannot use the network, read your
  home folder or change this checkout.
- Pushes a new branch and opens a pull request only when the tests pass and the
  second model proves no problem. The project's own checks then run on GitHub
  as for any other pull request. Never merges anything.
- `autofix off` stops it, also during a run.",
            self.slug,
            self.daily,
            self.provider.company(),
            self.provider.name(),
            self.editor,
            self.critic
        )
    }

    fn store(&self, root: &Path) -> io::Result<()> {
        let daily = self.daily.to_string();
        for (name, value) in [
            ("provider", self.provider.name()),
            ("editor", self.editor.as_str()),
            ("critic", self.critic.as_str()),
            ("daily", daily.as_str()),
        ] {
            save(root, &format!("{KEY}-{name}"), Some(value))?;
        }
        save(root, KEY, Some(&self.id))
    }
}

/// `autofix on` prints the terms. Only `--agree` saves them.
pub fn switch_on(root: &Path, args: &[String], mut out: impl Write) -> io::Result<()> {
    let (mut provider, mut editor, mut critic, mut daily, mut agree) =
        (None, None, None, DAILY, false);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--agree" {
            agree = true;
            continue;
        }
        let value = args.next().ok_or_else(crate::invalid)?;
        match arg.as_str() {
            "--with" => provider = Some(Provider::parse(value).ok_or_else(crate::invalid)?),
            "--editor" => editor = Some(value.clone()),
            "--critic" => critic = Some(value.clone()),
            "--daily" => daily = value.parse().map_err(|_| crate::invalid())?,
            _ => return Err(crate::invalid()),
        }
    }
    let provider = provider.unwrap_or(Provider::Codex);
    let (first, second) = provider.models();
    let choice = Choice::new(
        root,
        provider,
        editor.unwrap_or_else(|| first.into()),
        critic.unwrap_or_else(|| second.into()),
        daily,
    )?;
    if upgrade::legacy_active(root)? {
        return Err(io::Error::other(LEGACY));
    }
    choice.terms(&mut out)?;
    if agree {
        choice.store(root)?;
        writeln!(out, "\nAutomatic fixes are on in this clone.")
    } else {
        writeln!(
            out,
            "\nNothing is on yet. If the user agrees, repeat the command with --agree."
        )
    }
}

pub fn switch_off(root: &Path, mut out: impl Write) -> io::Result<()> {
    save(root, KEY, None)?;
    writeln!(
        out,
        "Automatic fixes are off in this clone. Open pull requests stay open."
    )
}

pub fn report(root: &Path, mut out: impl Write) -> io::Result<()> {
    match Choice::load(root)? {
        Some(choice) => {
            choice.terms(&mut out)?;
            writeln!(out, "\nAutomatic fixes are on in this clone.")
        }
        None => writeln!(out, "{OFF}"),
    }
}
