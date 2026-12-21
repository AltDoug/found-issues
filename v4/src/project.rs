//! Git supplies repository and policy information only. No shell, hooks or network.
use std::borrow::Cow;
use std::env;
use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

// Under some macOS sandboxes the /usr/bin/git launcher starts xcodebuild on
// every call because it can't cache the selected tool. Only take a shortcut
// for the two standard selections. Respect other PATHs and toolchain overrides.
#[cfg(any(target_os = "macos", test))]
fn selected_git(stdout: &[u8]) -> Option<&'static str> {
    match stdout {
        b"/Applications/Xcode.app/Contents/Developer\n" => {
            Some("/Applications/Xcode.app/Contents/Developer/usr/bin/git")
        }
        b"/Library/Developer/CommandLineTools\n" => {
            Some("/Library/Developer/CommandLineTools/usr/bin/git")
        }
        _ => None,
    }
}

#[cfg(target_os = "macos")]
fn git_program() -> &'static str {
    fn selected() -> Option<&'static str> {
        if ["DEVELOPER_DIR", "TOOLCHAINS", "SDKROOT", "GIT_EXEC_PATH"]
            .iter()
            .any(|name| env::var_os(name).is_some())
        {
            return None;
        }
        // A relative PATH element depends on the child process's cwd. An
        // inaccessible directory might still contain an executable shim.
        let first = env::split_paths(&env::var_os("PATH")?).find(|dir| {
            !dir.is_absolute()
                || !matches!(dir.join("git").symlink_metadata(),
                Err(e) if e.kind() == io::ErrorKind::NotFound)
        })?;
        if first != Path::new("/usr/bin") {
            return None;
        }
        let out = Command::new("/usr/bin/xcode-select")
            .arg("--print-path")
            .output()
            .ok()?;
        let path = selected_git(&out.stdout)?;
        (out.status.success() && out.stderr.is_empty() && Path::new(path).is_file()).then_some(path)
    }
    static PROGRAM: std::sync::LazyLock<&str> =
        std::sync::LazyLock::new(|| selected().unwrap_or("git"));
    *PROGRAM
}

#[cfg(not(target_os = "macos"))]
fn git_program() -> &'static str {
    "git"
}

pub fn command(dir: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(git_program());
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

pub fn apple_cache_warning(line: &str, launcher: &str) -> bool {
    line.strip_prefix(launcher)
        .and_then(|s| s.strip_prefix(": error: couldn't create cache file '/"))
        .and_then(|s| s.strip_suffix("' (errno=Operation not permitted)"))
        .and_then(|s| s.rsplit_once("/xcrun_db-"))
        .is_some_and(|(dir, suffix)| {
            !dir.is_empty()
                && !dir.contains('\'')
                && !dir.chars().any(char::is_control)
                && suffix.len() == 8
                && suffix.bytes().all(|b| b.is_ascii_alphanumeric())
        })
}

pub fn launcher_only(stderr: &[u8]) -> bool {
    std::str::from_utf8(stderr)
        .is_ok_and(|s| s.lines().all(|line| apple_cache_warning(line, "git")))
}

pub fn flag(dir: &Path, key: &str) -> io::Result<bool> {
    // An absent key is a successful, explicit false. A failed read is never
    // permission. Apple's Git launcher can report a separate cache failure
    // inside a host sandbox, even when Git returns a valid boolean.
    let out = git(dir, &["config", "--bool", "--get", "--default=false", key])?;
    if out.status.success() && launcher_only(&out.stderr) {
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

// Compare ledger and queue names without changing their spelling on disk.
// The original name remains mandatory for reads and index checks.
pub fn path_key(name: &str, ignore_case: bool) -> Cow<'_, str> {
    if ignore_case && (!name.is_ascii() || name.bytes().any(|b| b.is_ascii_uppercase())) {
        Cow::Owned(name.to_lowercase())
    } else {
        Cow::Borrowed(name)
    }
}

// Lookups work without Git. Only ask it about possible case aliases,
// once per invocation, and keep exact matching if the policy is unavailable.
pub fn path_matcher(dir: &Path) -> impl Fn(&str, &str) -> bool + '_ {
    let policy = std::cell::OnceCell::new();
    move |a, b| {
        if a == b {
            return true;
        }
        let alias = if a.is_ascii() && b.is_ascii() {
            a.eq_ignore_ascii_case(b)
        } else {
            path_key(a, true) == path_key(b, true)
        };
        alias && *policy.get_or_init(|| flag(dir, "core.ignorecase").unwrap_or(false))
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_developer_directories_select_git() {
        for root in [
            "/Applications/Xcode.app/Contents/Developer",
            "/Library/Developer/CommandLineTools",
        ] {
            let selection = format!("{root}\n");
            assert_eq!(
                selected_git(selection.as_bytes()).unwrap(),
                format!("{root}/usr/bin/git")
            );
            assert_eq!(selected_git(root.as_bytes()), None);
            assert_eq!(
                selected_git(format!("{selection}warning\n").as_bytes()),
                None
            );
        }
        assert_eq!(selected_git(b"/tmp/Other.app/Contents/Developer\n"), None);
    }
}
