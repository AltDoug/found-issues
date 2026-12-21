//! Git supplies repository and policy information only. No shell, hooks or network.
use std::env;
use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

pub fn command(dir: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .args([
            "--no-optional-locks",
            "--literal-pathspecs",
            "-c",
            "core.fsmonitor=false",
        ])
        .args(args)
        .stdin(Stdio::null())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_NO_REPLACE_OBJECTS", "1");
    cmd
}

fn git(dir: &Path, args: &[&str]) -> io::Result<std::process::Output> {
    command(dir, args).output()
}

fn object_id(out: std::process::Output) -> io::Result<String> {
    let value = std::str::from_utf8(&out.stdout)
        .ok()
        .and_then(|s| s.strip_suffix('\n'))
        .filter(|s| matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit()));
    value
        .filter(|_| out.status.success())
        .map(str::to_owned)
        .ok_or_else(|| io::Error::other("cannot identify committed source"))
}

// A comparison key, never a grant of authority. Include the branch even when
// switching branches would leave both the source and commit unchanged.
pub fn ticket(ledger: &Path, head: &str, line: usize, raw: &str) -> io::Result<String> {
    let root = ledger
        .parent()
        .ok_or_else(|| io::Error::other("no ledger parent"))?;
    let branch = git(root, &["symbolic-ref", "--quiet", "HEAD"])?;
    let reference = match branch.status.code() {
        Some(0) if branch.stdout.starts_with(b"refs/") => branch.stdout.as_slice(),
        Some(1) if branch.stdout.is_empty() => b"HEAD\n",
        _ => return Err(io::Error::other("cannot identify branch")),
    };
    let key = fingerprint(root, |input| {
        input.write_all(ledger.as_os_str().as_encoded_bytes())?;
        input.write_all(b"\0")?;
        input.write_all(reference)?;
        write!(input, "{head}\0{line}\0{raw}")
    })?;
    Ok(format!("{line}-{key}"))
}

// Git computes the comparison key without storing the input in the repository.
pub fn fingerprint(
    root: &Path,
    write: impl FnOnce(&mut dyn Write) -> io::Result<()>,
) -> io::Result<String> {
    let mut child = command(root, &["hash-object", "--no-filters", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let written = write(&mut child.stdin.take().unwrap());
    let out = child.wait_with_output()?;
    written?;
    object_id(out)
}

// Compare bytes, not only index flags. Do not invoke repository filters.
pub fn revision(root: &Path, file: &str, source: File) -> io::Result<String> {
    let head = object_id(git(root, &["rev-parse", "--verify", "HEAD^{commit}"])?)?;
    let executable = source.metadata()?.permissions().mode() & 0o100 != 0;
    let mode = if executable { "100755" } else { "100644" };
    // Feed Git the file we already checked, without resolving the path again.
    let current = object_id(
        command(root, &["hash-object", "--no-filters", "--stdin"])
            .stdin(source)
            .output()?,
    )?;
    let saved = git(root, &["ls-tree", "-z", &head, "--", file])?;
    let staged = git(root, &["ls-files", "--stage", "-z", "--", file])?;
    if !saved.status.success()
        || saved.stdout != format!("{mode} blob {current}\t{file}\0").as_bytes()
        || !staged.status.success()
        || staged.stdout != format!("{mode} {current} 0\t{file}\0").as_bytes()
    {
        return Err(io::Error::other("source has changed"));
    }
    Ok(head)
}

pub fn check_index(root: &Path, file: &Path) -> io::Result<()> {
    let file = file
        .to_str()
        .ok_or_else(|| io::Error::other("invalid ledger name"))?;
    let out = git(root, &["ls-files", "--unmerged", "-z", "--", file])?;
    if out.status.success() && out.stdout.is_empty() {
        Ok(())
    } else {
        Err(io::Error::other(
            "check unresolved ledger conflicts in the Git index",
        ))
    }
}

pub fn root() -> io::Result<PathBuf> {
    if [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_CONFIG",
        "GIT_CONFIG_PARAMETERS",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    ]
    .iter()
    .any(|k| env::var_os(k).is_some())
        || env::var_os("GIT_CONFIG_COUNT").is_some_and(|n| n != "0")
    {
        return Err(io::Error::other(
            "use a normal checkout without Git directory or policy overrides",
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

pub fn private(name: &str) -> bool {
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

pub fn source(root: &Path, name: &str, line: u64) -> io::Result<File> {
    if !relative(name) || line == 0 || private(name) {
        return Err(io::Error::other(
            "expected a non-sensitive project file and a positive line",
        ));
    }
    let mut file = crate::storage::open(root, &root.join(name), crate::storage::Access::Read)?;
    const MAX: u64 = 8 * 1024 * 1024;
    if file.metadata()?.len() > MAX {
        return Err(io::Error::other("source exceeds 8 MiB"));
    }
    let mut text = String::new();
    (&mut file).take(MAX + 1).read_to_string(&mut text)?;
    if text.len() as u64 > MAX || text.contains('\0') {
        return Err(io::Error::other("expected text source up to 8 MiB"));
    }
    if line > MAX || text.lines().nth((line - 1) as usize).is_none() {
        return Err(io::Error::other("source line missing"));
    }
    file.rewind()?;
    Ok(file)
}
