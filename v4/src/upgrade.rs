//! The sole remembered choice is an acknowledgement for this clone. It
//! carries no authority to run a worker, publish, spend or merge.
mod queue;

use crate::project;
use std::io::{self, Write};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

pub use queue::Jobs;

const KEY: &str = "found-issues.v4tracking";

fn unknown() -> io::Error {
    io::Error::other("Could not verify this clone's settings. New automation stays paused.")
}

pub fn one(root: &Path, args: &[&str], optional: bool) -> io::Result<Option<String>> {
    let result = project::command(root, args).output()?;
    if !project::launcher_only(&result.stderr) {
        return Err(unknown());
    }
    if optional && result.status.code() == Some(1) && result.stdout.is_empty() {
        return Ok(None);
    }
    let raw = std::str::from_utf8(&result.stdout).map_err(|_| unknown())?;
    let value = raw
        .strip_suffix('\n')
        .filter(|s| !s.is_empty() && !s.chars().any(char::is_control) && result.status.success())
        .ok_or_else(unknown)?;
    Ok(Some(value.to_owned()))
}

fn origin(root: &Path) -> io::Result<Option<(String, String)>> {
    let Some(configured) = one(root, &["config", "--get-all", "remote.origin.url"], true)? else {
        return Ok(None);
    };
    let expanded =
        one(root, &["remote", "get-url", "--all", "origin"], false)?.ok_or_else(unknown)?;
    Ok(Some((configured, expanded)))
}

/// Whether a 3.x worker may still fix and merge in this clone.
pub fn legacy_active(root: &Path) -> io::Result<bool> {
    Ok(!queue::paused()? && project::flag(root, "found-issues.autofix")?)
}

fn scope(root: &Path) -> io::Result<Option<String>> {
    if project::read_only(root)? || !legacy_active(root)? {
        return Ok(None);
    }
    let Some(urls) = origin(root)? else {
        return Ok(None);
    };
    if queue::slug(&urls)?.is_none() {
        return Ok(None);
    }
    identity(root, urls).map(Some)
}

/// The GitHub repository of origin and an identity of this clone and its destination.
pub fn destination(root: &Path) -> io::Result<(String, String)> {
    let urls =
        origin(root)?.ok_or_else(|| io::Error::other("this clone has no origin on GitHub"))?;
    let slug = queue::slug(&urls)?
        .ok_or_else(|| io::Error::other("this clone has no origin on GitHub"))?
        .to_owned();
    Ok((slug, identity(root, urls)?))
}

fn identity(root: &Path, urls: (String, String)) -> io::Result<String> {
    let common = one(root, &["rev-parse", "--git-common-dir"], false)?.ok_or_else(unknown)?;
    let dir = root.join(common).canonicalize()?;
    // Git follows config symlinks on write. Only acknowledge this clone
    // when the shared worktree config is a single local regular file.
    let config = dir.join("config").symlink_metadata()?;
    if !config.is_file() || config.nlink() != 1 || config.permissions().readonly() {
        return Err(unknown());
    }
    let push = one(
        root,
        &["remote", "get-url", "--push", "--all", "origin"],
        false,
    )?
    .ok_or_else(unknown)?;
    // Relative local destinations can resolve differently in linked worktrees.
    if !Path::new(&push).is_absolute()
        && !push
            .split_once(':')
            .is_some_and(|(host, _)| !host.is_empty() && !host.contains('/'))
    {
        return Err(unknown());
    }
    // Keep all URL text out of reports and the saved acknowledgement.
    let bytes = serde_json::to_vec(&("tracking-only-v1", dir, urls, push))?;
    project::fingerprint(root, |input| input.write_all(&bytes))
}

fn saved(root: &Path) -> io::Result<Option<String>> {
    let value = one(root, &["config", "--local", "--get-all", KEY], true)?;
    if value
        .as_ref()
        .is_some_and(|s| !matches!(s.len(), 40 | 64) || !s.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(unknown());
    }
    Ok(value)
}

pub fn pending(root: &Path) -> io::Result<bool> {
    Ok(match scope(root)? {
        Some(id) => saved(root)? != Some(id),
        None => false,
    })
}

fn remember(root: &Path) -> io::Result<()> {
    let existing = saved(root)?;
    let id =
        scope(root)?.ok_or_else(|| io::Error::other("No writable 3.x opt-in to acknowledge."))?;
    if existing.as_ref() != Some(&id) {
        let result = project::command(root, &["config", "--local", KEY, &id]).output()?;
        if !result.status.success()
            || !project::launcher_only(&result.stderr)
            || saved(root)?.as_ref() != Some(&id)
            || scope(root)? != Some(id)
        {
            return Err(unknown());
        }
    }
    Ok(())
}

pub fn report(save: bool, mut out: impl Write) -> io::Result<()> {
    let root = project::root()?;
    if save {
        remember(&root)?;
    }
    writeln!(
        out,
        "{}",
        match crate::auto::enabled() {
            true => "4.x opens a pull request when you ask for one. No merge permission.",
            false => "4.x tracks only. New automation is paused. No PR or merge permission.",
        }
    )?;
    match scope(&root) {
        Ok(Some(id)) => match saved(&root) {
            Ok(Some(value)) if value == id => writeln!(out, "Tracking only confirmed for this clone and destination.")?,
            Ok(_) =>
                writeln!(out, "3.x enabled automatic fixes and merging. Run upgrade --track-only to remember tracking only for this clone, or decide later.")?,
            _ => writeln!(out, "3.x enabled automatic fixes. Cannot confirm the local choice here.")?,
        },
        Ok(None) => writeln!(out, "No active 3.x opt-in to acknowledge in this checkout.")?,
        Err(_) => writeln!(out, "3.x permissions unknown.")?,
    }
    match Jobs::inspect(&root) {
        Ok(jobs) => jobs.describe(&mut out)?,
        Err(_) => writeln!(
            out,
            "Local 3.x work unknown. Inspect the old queue before preparing another patch."
        )?,
    }
    writeln!(out, "3.x workers and settings are unchanged. Check old destinations, remote PRs and armed merges separately. Rollback can restart automatic work.")
}
