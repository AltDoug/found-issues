//! How to call this program. An older one can have the same name.
use crate::project::slashes;
use same_file::is_same_file;
use std::env;
use std::path::{Path, PathBuf};

const NAME: &str = "found-issues";

/// Ready for a shell. A name can contain more than letters.
pub fn quoted(path: &str) -> String {
    let path = crate::project::slashes(Path::new(path));
    let plain = |c: char| c.is_alphanumeric() || "/._-:+@%".contains(c);
    if path.chars().all(plain) {
        path
    } else {
        format!("'{}'", path.replace('\'', r"'\''"))
    }
}

/// The file that people and agents start. In the plugin a small script chooses
/// the program for this computer and says where it is itself.
pub fn own() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    let script = env::var_os("FOUND_ISSUES_SELF").map(PathBuf::from);
    // The variable can come from another copy that started a shell.
    let ours = |script: &PathBuf| {
        let programs = script.parent()?.parent()?.join("programs");
        let programs = programs.canonicalize().ok()?;
        Some(exe.canonicalize().ok()?.starts_with(programs))
    };
    match script {
        Some(script) if ours(&script) == Some(true) => Some(script),
        _ => Some(exe),
    }
}

/// Whether Claude Code or Codex installed this copy. Both keep their plugins in
/// such a folder, and Antigravity doesn't.
pub fn from_a_cache() -> bool {
    own().is_some_and(|own| slashes(&own).contains("/plugins/cache/"))
}

/// Whether this copy stands inside a skill and not in the plugin's own folder.
pub fn in_a_skill() -> bool {
    let root = own().and_then(|own| Some(own.parent()?.parent()?.to_owned()));
    root.is_some_and(|root| root.join("SKILL.md").is_file())
}

/// The way it was called just now, for the commands in an answer.
pub fn me() -> String {
    if env::var_os("FOUND_ISSUES_SELF").is_some() {
        return for_shell(Some("any"));
    }
    let called = env::args().next().unwrap_or_default();
    if called.contains(['/', '\\']) {
        quoted(&called)
    } else {
        NAME.into()
    }
}

/// A path for reading, short if it is in the user's own folder.
pub fn tilde(path: &Path) -> String {
    let home = env::home_dir().filter(|home| home.parent().is_some());
    let inside = home.and_then(|home| Some(slashes(path.strip_prefix(home).ok()?)));
    inside.map_or_else(|| slashes(path), |path| format!("~/{path}"))
}

/// What to type in the shell of a session. The short name works if it leads
/// here. Claude Code adds a plugin's commands after all the others, so any
/// other program with this name would win.
pub fn for_shell(host: Option<&str>) -> String {
    let Some(own) = own() else {
        return NAME.into();
    };
    let home = env::home_dir().unwrap_or_default();
    let usual = [
        home.join(".local/bin"),
        "/usr/local/bin".into(),
        "/opt/homebrew/bin".into(),
    ];
    let path = env::var_os("PATH").unwrap_or_default();
    let folders = env::split_paths(&path).chain(usual);
    match first(folders, &own) {
        Some(true) => NAME.into(),
        None if host.is_none() => NAME.into(),
        _ => quoted(&own.to_string_lossy()),
    }
}

/// Whether the first program with our name is this one. On Windows a shell
/// also starts `found-issues` without an ending: 3.x is such a script, and
/// ours stands beside the program.
fn first(folders: impl Iterator<Item = PathBuf>, own: &Path) -> Option<bool> {
    let names = [own.file_stem()?, own.file_name()?];
    folders
        .flat_map(|folder| names.map(|name| folder.join(name)))
        .find(|path| path.symlink_metadata().is_ok())
        .map(|path| {
            let same = |a: &Path, b: &Path| is_same_file(a, b).unwrap_or(false);
            same(&path, own)
                || path
                    .parent()
                    .zip(own.parent())
                    .is_some_and(|(a, b)| same(a, b))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::Folder;
    use std::fs;

    #[test]
    fn another_program_with_the_same_name_is_noticed() {
        let folder = Folder::new();
        let make = |name: &str| {
            let path = folder.0.join(name);
            fs::create_dir(&path).unwrap();
            fs::write(path.join(NAME), name).unwrap();
            path
        };
        let (ours, other, empty) = (make("ours"), make("other"), folder.0.join("none"));
        let own = ours.join(NAME);
        let look = |folders: &[&PathBuf]| first(folders.iter().map(|p| p.to_path_buf()), &own);
        assert_eq!(look(&[&empty, &ours, &other]), Some(true));
        assert_eq!(look(&[&empty, &other, &ours]), Some(false));
        assert_eq!(look(&[&empty]), None);
        let windows = ours.join("found-issues.exe");
        fs::write(&windows, "program").unwrap();
        assert_eq!(first([ours.clone()].into_iter(), &windows), Some(true));
        assert_eq!(first([other, ours].into_iter(), &windows), Some(false));
        assert_eq!(quoted("/a.b-c/found-issues"), "/a.b-c/found-issues");
        assert_eq!(quoted("/a b/found-issues"), "'/a b/found-issues'");
        assert_eq!(quoted("/it's (x)/f"), r"'/it'\''s (x)/f'");
    }
}
