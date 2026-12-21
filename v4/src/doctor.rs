//! Inspect state only on request. Never run a registered hook or report its text.
use crate::{project, storage};
use serde_json::Value;
use std::env;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

const LEGACY: &str = "env FOUND_ISSUES_HARNESS=codex ";

fn legacy_hooks(json: &Value) -> Option<bool> {
    let mut found = false;
    for groups in json.get("hooks")?.as_object()?.values() {
        for group in groups.as_array()? {
            for handler in group.get("hooks")?.as_array()? {
                if handler.get("type")?.as_str()? == "command" {
                    let cmd = handler.get("command")?.as_str()?;
                    found |= cmd
                        .strip_prefix(LEGACY)
                        .is_some_and(|s| !s.trim().is_empty());
                }
            }
        }
    }
    Some(found)
}

fn codex() -> Option<bool> {
    let home = env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".codex")))
        .filter(|p| p.is_absolute())?;
    let path = home.join("hooks.json");
    if matches!(path.symlink_metadata(), Err(e) if e.kind() == io::ErrorKind::NotFound) {
        return Some(false);
    }
    let file = storage::open(&home, &path, storage::Access::Read).ok()?;
    let mut buf = Vec::new();
    const MAX: u64 = 1_048_576;
    file.take(MAX + 1).read_to_end(&mut buf).ok()?;
    if buf.len() as u64 > MAX {
        return None;
    }
    legacy_hooks(&serde_json::from_slice(&buf).ok()?)
}

pub fn report(check_codex: bool, mut out: impl Write) -> io::Result<()> {
    writeln!(
        out,
        "Found Issues {} · Tracking only. No background jobs or merges.",
        env!("CARGO_PKG_VERSION")
    )?;
    match project::root() {
        Err(_) => writeln!(
            out,
            "Git checkout unavailable. Open a worktree to record issues or review a fix."
        )?,
        Ok(root) => {
            writeln!(
                out,
                "{}",
                match project::read_only(&root) {
                    Ok(false) => "Repository policy allows recording.",
                    Ok(true) => "Read-only checkout. Recording and patch preparation are disabled.",
                    Err(_) =>
                        "Repository policy unknown. Recording and patch preparation are disabled.",
                }
            )?;
            writeln!(out, "{}", match project::flag(&root, "found-issues.autofix") {
                Ok(true) => "3.x automatic fixes are paused in this preview. Check existing 3.x workers and merge permissions before rollback.",
                Ok(false) => "No 3.x opt-in detected here.",
                Err(_) => "3.x permissions unknown. Review them before rollback.",
            })?;
        }
    }
    match storage::Ledger::locate(Path::new("."), None).and_then(|s| s.read()) {
        Err(_) => writeln!(
            out,
            "Cannot safely read the ledger. Check its path, permissions and size."
        )?,
        Ok(data) => {
            let mut count = 0;
            let warnings =
                reader::ledger::visit(&data, Some(reader::parse::Status::Open), |_| count += 1);
            writeln!(out, "{count} open issues.")?;
            if !warnings.is_empty() {
                writeln!(
                    out,
                    "Incomplete list. Resolve conflicts or unknown statuses before recording."
                )?;
            }
        }
    }
    if check_codex {
        writeln!(out, "{}", match codex() {
            Some(true) => "Codex 3.x user hooks detected. They can run older code or point at a removed version. Use a separate profile for this preview.",
            None => "Codex user hook state unknown. Check hooks.json before any change.",
            Some(false) => "No legacy Codex registrations detected in this profile's hooks.json.",
        })?;
        writeln!(
            out,
            "Review active hooks and trust in /hooks. Explicit commands work without hooks."
        )?;
    }
    Ok(())
}
