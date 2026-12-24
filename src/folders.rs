//! The folders of this computer, written in a way that names nobody.
use crate::project::{real, slashes, Project};
use std::env;
use std::path::PathBuf;

/// For a text that leaves this computer. A path often holds the name of the
/// user, or of a client.
pub fn short(text: &str, project: &Project) -> String {
    let home = env::home_dir().unwrap_or_default();
    let mut folders = vec![
        (project.root.clone(), "."),
        // The way to it can lead over a link.
        (real(&home).unwrap_or_default(), "~"),
        (home, "~"),
    ];
    if cfg!(windows) {
        // Windows can write the user's name in a short way there.
        folders.push((env::temp_dir(), "%TEMP%"));
    }
    shorten(text, &folders)
}

pub fn shorten(text: &str, folders: &[(PathBuf, &str)]) -> String {
    let mut text = text.to_owned();
    for (folder, short) in folders {
        for name in names(&slashes(folder)) {
            text = without(&text, &name, short);
        }
    }
    text
}

/// The other names of a folder.
fn names(folder: &str) -> Vec<String> {
    let folder = folder.trim_end_matches('/');
    if folder.len() < 4 {
        return Vec::new();
    }
    // A Mac has two names for its temporary folders.
    let mut names = vec![format!("/private{folder}"), folder.to_owned()];
    names.extend(folder.strip_prefix("/private").map(str::to_owned));
    if let Some((drive, rest)) = folder.split_once(":/") {
        // In Git Bash.
        names.push(format!("/{drive}/{rest}"));
    }
    names
}

/// How long this folder is at the start of the text, in any spelling: with both
/// kinds of slashes, in JSON, in a shell or an address, and with other capitals.
fn written(text: &str, folder: &str) -> Option<usize> {
    let mut at = 0;
    for sign in folder.chars() {
        let rest = &text[at..];
        let ways: &[&str] = match sign {
            '/' => &[r"\/", r"\\", "/", r"\"],
            ' ' => &[r"\ ", "%20", " "],
            _ => &[],
        };
        let first = rest.chars().next()?;
        at += match ways.iter().find(|way| rest.starts_with(**way)) {
            Some(way) => way.len(),
            None if ways.is_empty() && first.to_lowercase().eq(sign.to_lowercase()) => {
                first.len_utf8()
            }
            None => return None,
        };
    }
    Some(at)
}

fn without(text: &str, folder: &str, short: &str) -> String {
    // Another folder can start with the same name.
    let ends = |after: &&str| {
        let mut next = after.chars();
        match next.next() {
            Some('.') => !next.next().is_some_and(char::is_alphanumeric),
            Some(sign) => !(sign.is_alphanumeric() || "-_".contains(sign)),
            None => true,
        }
    };
    let mut out = String::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let after = written(rest, folder).map(|length| &rest[length..]);
        rest = match after.filter(ends) {
            Some(after) => {
                out += short;
                after
            }
            None => {
                out.push(first);
                &rest[first.len_utf8()..]
            }
        };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_goes_in_every_spelling() {
        let clean = |text: &str, folder| {
            let names = names(folder);
            names
                .iter()
                .fold(text.to_owned(), |text, name| without(&text, name, "~"))
        };
        for text in [
            r"C:\Users\Änn Lee\x",
            r"c:/users/änn lee\x",
            r"/c/Users/Änn\ Lee/x",
            r"C:\\Users\\Änn Lee\x",
            r"C:\/Users\/Änn Lee/x",
            "C:/Users/Änn%20Lee/x",
        ] {
            let left = clean(text, "C:/Users/Änn Lee").replace('\\', "/");
            assert_eq!(left, "~/x", "{text}");
        }
        assert_eq!(
            clean("/Users/ann, /private/Users/ann/a", "/Users/ann"),
            "~, ~/a"
        );
        assert_eq!(clean("in /var/x/a", "/private/var/x"), "in ~/a");
        // Somebody else.
        for text in ["/Users/anna/a", "/Users/ann.old/a", "/Users/ann-2"] {
            assert_eq!(clean(text, "/Users/ann"), text);
        }
        assert_eq!(clean("in /Users/ann.", "/Users/ann/"), "in ~.");
        assert_eq!(clean("a/b", "/"), "a/b");
    }
}
