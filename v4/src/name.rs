//! How to call this program. An older one can have the same name.
use same_file::is_same_file;
use std::env;
use std::path::{Path, PathBuf};

const NAME: &str = "found-issues";

fn quoted(path: &str) -> String {
    let path = path.replace('\\', "/");
    if path.contains(' ') {
        format!("'{path}'")
    } else {
        path
    }
}

/// The way it was called just now, for the commands in an answer.
pub fn me() -> String {
    let called = env::args().next().unwrap_or_default();
    if called.contains(['/', '\\']) {
        quoted(&called)
    } else {
        NAME.into()
    }
}

/// What to type in the shell of a session. The short name works if it leads
/// here. Claude Code adds a plugin's commands after all the others, so any
/// other program with this name would win.
pub fn for_shell(host: Option<&str>) -> String {
    let Ok(own) = env::current_exe() else {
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

/// Whether the first program with our name is this one.
fn first(folders: impl Iterator<Item = PathBuf>, own: &Path) -> Option<bool> {
    let file = own.file_name()?;
    folders
        .map(|folder| folder.join(file))
        .find(|path| path.symlink_metadata().is_ok())
        .map(|path| is_same_file(path, own).unwrap_or(false))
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
        assert_eq!(quoted("/a b/found-issues"), "'/a b/found-issues'");
    }
}
