use crate::parse::{parse, Entry, Status};
use serde::Serialize;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

fn variants(dir: &Path, name: &str) -> io::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry
            .file_name()
            .to_str()
            .is_some_and(|s| s.eq_ignore_ascii_case(name))
        {
            paths.push(entry.path());
        }
    }
    paths.sort_unstable();
    Ok(paths)
}

fn in_dir(dir: &Path) -> io::Result<Option<PathBuf>> {
    let exact = dir.join("docs/found-issues.md");
    if exact.is_file() {
        return Ok(Some(exact));
    }
    for docs in variants(dir, "docs")? {
        if docs.is_dir() {
            for candidate in variants(&docs, "found-issues.md")? {
                if candidate.is_file() {
                    return Ok(Some(candidate));
                }
            }
        }
    }
    let dotfile = dir.join(".found-issues.md");
    Ok(dotfile.is_file().then_some(dotfile))
}

fn find(start: &Path, confined: bool) -> io::Result<Option<PathBuf>> {
    let root = match start.canonicalize() {
        Ok(root) if root.is_dir() => root,
        Ok(_) => return Ok(None),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    for dir in root.ancestors().take_while(|p| p.parent().is_some()) {
        if let Some(path) = in_dir(dir)? {
            if confined {
                let target = path.canonicalize()?;
                if !target.starts_with(dir) {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "ledger points outside its project directory",
                    ));
                }
                return Ok(Some(target));
            }
            return Ok(Some(path));
        }
        // .git can be a directory, a linked worktree file or a submodule file.
        if dir.join(".git").try_exists()? {
            break;
        }
    }
    Ok(None)
}

#[derive(Default, Serialize)]
pub struct Warnings {
    unknown_statuses: usize,
    conflicts: usize,
}

impl Warnings {
    pub fn is_empty(&self) -> bool {
        self.unknown_statuses == 0 && self.conflicts == 0
    }
}

pub fn entries(data: &str, filter: Option<Status>) -> (Vec<Entry<'_>>, Warnings) {
    let mut result = Vec::new();
    let mut warnings = Warnings::default();
    let mut conflict = false;
    for (index, line) in data.lines().enumerate() {
        if line.starts_with("<<<<<<< ") {
            conflict = true;
            warnings.conflicts += 1;
        } else if line.starts_with(">>>>>>> ") {
            conflict = false;
        } else if !conflict {
            if let Some(entry) = parse(index + 1, line) {
                if filter.is_none() || filter == Some(entry.status) {
                    result.push(entry);
                }
            } else if line.starts_with("- [") && line.contains(']') {
                warnings.unknown_statuses += 1;
            }
        }
    }
    (result, warnings)
}

pub fn read(start: &Path, confined: bool) -> io::Result<String> {
    let Some(path) = find(start, confined)? else {
        return Ok(String::new());
    };
    let data = fs::read_to_string(path)?;
    let keep = |c: &char| *c >= ' ' || matches!(c, '\n' | '\t');
    if data.chars().all(|c| keep(&c)) {
        return Ok(data);
    }
    // Filter controls only after recognizing the original bullet. Corrupt
    // text must not turn into a new open issue or a conflict delimiter.
    let mut clean = String::with_capacity(data.len());
    for line in data.split_inclusive('\n') {
        if Status::prefix(line).is_some() {
            clean.extend(line.chars().filter(keep));
        } else {
            clean.push_str(line);
        }
    }
    Ok(clean)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unclosed_conflict_never_returns_either_side() {
        let data = "- [open] 2026-12-21 a — x\r\n<<<<<<< HEAD\n- [fixed] 2026-12-21 b — y\n=======\n- [open] 2026-12-21 c — z";
        let (rows, warnings) = entries(data, None);
        assert_eq!(warnings.conflicts, 1);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].path, Some("a"));
        assert!(!rows[0].raw.ends_with('\r'));
    }
}
