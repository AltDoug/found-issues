//! Git supplies repository and policy information only. No shell, hooks or network.
use std::env;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

fn git(dir: &Path, args: &[&str]) -> io::Result<std::process::Output> {
    Command::new("git")
        .current_dir(dir)
        .args(["--no-optional-locks", "-c", "core.fsmonitor=false"])
        .args(args)
        .stdin(Stdio::null())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .output()
}

fn object_id(root: &Path, args: &[&str]) -> io::Result<String> {
    let out = git(root, args)?;
    let value = std::str::from_utf8(&out.stdout)
        .ok()
        .and_then(|s| s.strip_suffix('\n'))
        .filter(|s| matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit()));
    value
        .filter(|_| out.status.success())
        .map(str::to_owned)
        .ok_or_else(|| io::Error::other("cannot identify committed source"))
}

// Compare bytes, not only index flags. Do not invoke repository filters.
pub fn revision(root: &Path, file: &str) -> io::Result<String> {
    let head = object_id(root, &["rev-parse", "--verify", "HEAD^{commit}"])?;
    let saved = object_id(
        root,
        &["rev-parse", "--verify", &format!("{head}:./{file}")],
    )?;
    let current = object_id(root, &["hash-object", "--no-filters", "--", file])?;
    let staged = object_id(root, &["rev-parse", "--verify", &format!(":./{file}")])?;
    if saved != current || staged != saved {
        return Err(io::Error::other("source has changed"));
    }
    Ok(head)
}

pub fn root() -> io::Result<PathBuf> {
    if ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"]
        .iter()
        .any(|k| env::var_os(k).is_some())
    {
        return Err(io::Error::other(
            "use a normal checkout without Git directory overrides",
        ));
    }
    let out = git(Path::new("."), &["rev-parse", "--show-toplevel"])?;
    let path = std::str::from_utf8(&out.stdout)
        .ok()
        .and_then(|s| s.strip_suffix('\n'))
        .filter(|s| !s.contains(['\r', '\n']))
        .map(PathBuf::from)
        .filter(|p| out.status.success() && p.is_absolute() && p.join(".git").exists())
        .ok_or_else(|| io::Error::other("run in a Git checkout"))?
        .canonicalize()?;
    if !env::current_dir()?.starts_with(&path) {
        return Err(io::Error::other("Git root outside this checkout"));
    }
    Ok(path)
}

pub fn flag(dir: &Path, key: &str) -> io::Result<bool> {
    // An absent key is a successful, explicit false. A failed read is never
    // permission. Apple's Git launcher can report a separate cache failure
    // inside a host sandbox, even when Git returns a valid boolean.
    let out = git(dir, &["config", "--bool", "--get", "--default=false", key])?;
    let cache_only = std::str::from_utf8(&out.stderr).is_ok_and(|s| {
        s.lines().all(|line| {
            line.starts_with("git: error: couldn't create cache file '/")
                && line.contains("/xcrun_db-")
                && line.ends_with("' (errno=Operation not permitted)")
        })
    });
    if out.status.success() && cache_only {
        match out.stdout.as_slice() {
            b"true\n" => return Ok(true),
            b"false\n" => return Ok(false),
            _ => (),
        }
    }
    Err(io::Error::other(format!("could not read {key}")))
}

pub fn writable() -> io::Result<PathBuf> {
    let root = root()?;
    if read_only(&root)? {
        return Err(io::Error::other("read-only checkout"));
    }
    Ok(root)
}

pub fn read_only(root: &Path) -> io::Result<bool> {
    let read_only = match env::var("FOUND_ISSUES_READONLY") {
        Err(env::VarError::NotPresent) => false,
        Ok(v) => !matches!(
            v.to_ascii_lowercase().as_str(),
            "" | "0" | "false" | "no" | "off"
        ),
        _ => true,
    };
    Ok(read_only || flag(root, "found-issues.readonly")?)
}

pub fn relative(s: &str) -> bool {
    !s.is_empty()
        && !s.contains(['\\', ':'])
        && !s.chars().any(char::is_control)
        && !s.contains(unsafe_character)
        && s.split('/')
            .all(|c| !matches!(c, "" | "." | "..") && !c.eq_ignore_ascii_case(".git"))
        && Path::new(s)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

pub fn unsafe_character(c: char) -> bool {
    (c.is_control() && !matches!(c, '\n' | '\t' | '\r'))
        || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

fn private(name: &str) -> bool {
    name.split('/').any(|s| {
        let component = s.to_ascii_lowercase();
        let part = component.as_str();
        matches!(
            part,
            ".env"
                | ".netrc"
                | ".npmrc"
                | ".pypirc"
                | ".ssh"
                | ".aws"
                | "id_rsa"
                | "id_ed25519"
                | "id_ecdsa"
                | "credentials.json"
        ) || (part.starts_with(".env.")
            && !matches!(part, ".env.example" | ".env.sample" | ".env.template"))
            || [".pem", ".key", ".p12", ".pfx"]
                .iter()
                .any(|suffix| part.ends_with(suffix))
    })
}

pub fn source(root: &Path, name: &str, line: u64) -> io::Result<()> {
    use std::io::Read;
    if !relative(name) || line == 0 || private(name) {
        return Err(io::Error::other(
            "expected a non-sensitive project file and a positive line",
        ));
    }
    let file = crate::storage::open(root, &root.join(name), crate::storage::Access::Read)?;
    // Bound both the work and the allocation for a bogus line in a giant file.
    let mut chunks = file.take(8 * 1024 * 1024);
    let mut buf = [0; 8192];
    let mut current = 1;
    loop {
        let n = chunks.read(&mut buf)?;
        if n == 0 {
            return Err(io::Error::other(
                "source line missing or beyond the first 8 MiB",
            ));
        }
        if buf[..n].contains(&0) {
            return Err(io::Error::other("expected text source"));
        }
        for byte in &buf[..n] {
            if current == line {
                return Ok(());
            }
            current += u64::from(*byte == b'\n');
        }
    }
}
