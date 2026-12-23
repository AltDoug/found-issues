//! A replayable Git patch for one file, whatever the user's diff settings are.
use crate::fix::snapshot::{patch_git, write};
use std::fs;
use std::path::Path;

pub fn patch(
    private: &Path,
    name: &str,
    old: &str,
    new: &str,
    context: u32,
) -> Result<String, String> {
    let failed = |_| "Cannot compare the change with the original.".to_owned();
    let dir = private.join("diff");
    // One comparison at a time. Remove only the folder this function made.
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(failed)?;
    }
    let (a, b) = (format!("a/{name}"), format!("b/{name}"));
    write(&dir.join(&a), 0o600, old.as_bytes()).map_err(failed)?;
    write(&dir.join(&b), 0o600, new.as_bytes()).map_err(failed)?;
    let out = patch_git(&dir)
        .args([
            "diff",
            "--no-index",
            "--no-prefix",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
        ])
        .args([format!("--unified={context}"), "--".into(), a, b])
        .output()
        .map_err(failed)?;
    fs::remove_dir_all(&dir).map_err(failed)?;
    match (out.status.code(), String::from_utf8(out.stdout)) {
        (Some(0 | 1), Ok(text)) => Ok(text),
        _ => Err("Cannot compare the change with the original.".into()),
    }
}
