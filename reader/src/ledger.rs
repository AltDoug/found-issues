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

pub fn in_dir(dir: &Path) -> io::Result<Option<PathBuf>> {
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

pub fn find(start: &Path, confined: bool) -> io::Result<Option<PathBuf>> {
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
    pub unknown_statuses: usize,
    pub conflicts: usize,
}

impl Warnings {
    pub fn is_empty(&self) -> bool {
        self.unknown_statuses == 0 && self.conflicts == 0
    }
}

// Keep a single parsed record at a time, including for a full JSON export.
pub fn write_json(out: impl io::Write, data: &str, filter: Option<Status>) -> io::Result<()> {
    use serde::Serializer;
    let mut warnings = Warnings::default();
    serde_json::Serializer::new(out).collect_seq(scan(data, filter, &mut warnings))?;
    Ok(())
}

pub fn visit<'a>(
    data: &'a str,
    filter: Option<Status>,
    use_entry: impl FnMut(Entry<'a>),
) -> Warnings {
    let mut warnings = Warnings::default();
    scan(data, filter, &mut warnings).for_each(use_entry);
    warnings
}

// Git permits short conflict-marker-size values. Match complete tokens so
// Markdown tags and block quotes outside a conflict stay ordinary text.
fn marker(line: &str, ch: char) -> usize {
    let rest = line.trim_start_matches(ch);
    let width = line.len() - rest.len();
    if width >= 7 || rest.is_empty() || rest.starts_with(' ') {
        width
    } else {
        0
    }
}

fn scan<'a: 'w, 'w>(
    data: &'a str,
    filter: Option<Status>,
    warnings: &'w mut Warnings,
) -> impl Iterator<Item = Entry<'a>> + 'w {
    let mut depth = 0usize;
    let mut width = 0;
    data.lines().enumerate().filter_map(move |(index, line)| {
        let start = marker(line, '<');
        if start > 0 {
            if depth == 0 {
                width = start;
            }
            depth += 1;
            warnings.conflicts += 1;
        } else if depth > 0 && marker(line, '>') == width {
            depth -= 1;
        } else if depth == 0 && line.starts_with(">>>>>>>") {
            warnings.conflicts += 1;
        } else if depth == 0 {
            if let Some(entry) = parse(index + 1, line) {
                if filter.is_none() || filter == Some(entry.status) {
                    return Some(entry);
                }
            } else if line.starts_with("- [") && line.contains(']') {
                warnings.unknown_statuses += 1;
            }
        }
        None
    })
}

pub fn read(start: &Path, confined: bool) -> io::Result<String> {
    let Some(path) = find(start, confined)? else {
        return Ok(String::new());
    };
    Ok(normalize(fs::read_to_string(path)?))
}

pub fn normalize(data: String) -> String {
    let control = |c: char| c.is_ascii_control() && !matches!(c, '\n' | '\t');
    if !data.contains(control) {
        return data;
    }
    // The last line may end in CR without the LF that followed other lines.
    let data = data.strip_suffix('\r').unwrap_or(&data);
    // Dropping a control could turn "P<ESC>R" into a confirmed reference.
    data.replace("\r\n", "\n").replace(control, "�")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unclosed_conflict_never_returns_either_side() {
        let data = "- [open] 2026-12-21 a — x\r\n<<<<<<< HEAD\n- [fixed] 2026-12-21 b — y\n=======\n- [open] 2026-12-21 c — z";
        let mut rows = vec![];
        let warnings = visit(data, None, |row| rows.push(row));
        assert_eq!(warnings.conflicts, 1);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].path, Some("a"));
        assert!(!rows[0].raw.ends_with('\r'));
    }
}
