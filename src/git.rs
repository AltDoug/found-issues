//! Run Git. Nothing here asks the user or waits without an end.
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::thread;
use std::time::{Duration, Instant};

/// For anything that only reads or writes this clone.
const USUAL: Duration = Duration::from_secs(60);

// Inside some macOS sandboxes /usr/bin/git starts xcodebuild on every call,
// because it can't remember the selected tools. Use the tool behind it if the
// standard one is selected. Respect another PATH and other overrides.
#[cfg(target_os = "macos")]
fn program() -> &'static str {
    use std::env;
    fn selected() -> Option<&'static str> {
        let changed = ["DEVELOPER_DIR", "TOOLCHAINS", "SDKROOT", "GIT_EXEC_PATH"];
        if changed.iter().any(|name| env::var_os(name).is_some()) {
            return None;
        }
        let path = env::var_os("PATH")?;
        let first = env::split_paths(&path).find(|dir| dir.join("git").symlink_metadata().is_ok());
        if first? != Path::new("/usr/bin") {
            return None;
        }
        let link = std::fs::read_link("/var/db/xcode_select_link").ok()?;
        [
            "/Applications/Xcode.app/Contents/Developer",
            "/Library/Developer/CommandLineTools",
        ]
        .into_iter()
        .zip([
            "/Applications/Xcode.app/Contents/Developer/usr/bin/git",
            "/Library/Developer/CommandLineTools/usr/bin/git",
        ])
        .find(|(folder, git)| link == Path::new(folder) && Path::new(git).is_file())
        .map(|(_, git)| git)
    }
    static PROGRAM: std::sync::LazyLock<&str> =
        std::sync::LazyLock::new(|| selected().unwrap_or("git"));
    *PROGRAM
}

#[cfg(not(target_os = "macos"))]
fn program() -> &'static str {
    "git"
}

fn command(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(program());
    // Nothing from a Git command that may have started us.
    for name in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_NAMESPACE",
        "GIT_PREFIX",
    ] {
        command.env_remove(name);
    }
    command
        .current_dir(dir)
        .args(["--no-optional-locks", "--literal-pathspecs"])
        .args(["-c", "core.fsmonitor=false", "-c", "core.quotePath=false"])
        // It would start the program that the project names for signatures.
        .args(["-c", "log.showSignature=false"])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0");
    command
}

/// Start a program, hand it the input and wait for it, but not for ever.
pub fn run(mut command: Command, input: &str, limit: Duration) -> io::Result<Output> {
    /// Read to the end in the background, so that no side waits for the other.
    fn all(from: Option<impl Read + Send + 'static>) -> Receiver<Vec<u8>> {
        let (send, receive) = channel();
        thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut from) = from {
                let _ = from.read_to_end(&mut bytes);
            }
            let _ = send.send(bytes);
        });
        receive
    }
    let piped = match input {
        "" => Stdio::null(),
        _ => Stdio::piped(),
    };
    let mut child = command
        .stdin(piped)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let (out, err) = (all(child.stdout.take()), all(child.stderr.take()));
    if let Some(mut stdin) = child.stdin.take() {
        let input = input.to_owned();
        thread::spawn(move || stdin.write_all(input.as_bytes()));
    }
    // A program that has ended closes both.
    let end = Instant::now() + limit;
    let rest = || end.saturating_duration_since(Instant::now());
    let both = out
        .recv_timeout(rest())
        .ok()
        .zip(err.recv_timeout(rest()).ok());
    let Some((stdout, stderr)) = both else {
        let _ = child.kill();
        let _ = child.wait();
        let why = format!("no answer after {} seconds", limit.as_secs());
        return Err(io::Error::new(io::ErrorKind::TimedOut, why));
    };
    Ok(Output {
        status: child.wait()?,
        stdout,
        stderr,
    })
}

/// What it printed, or why it failed.
pub fn said(name: &str, out: &Output) -> io::Result<String> {
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let why = String::from_utf8_lossy(&out.stderr);
    Err(io::Error::other(format!("{name}: {}", why.trim())))
}

fn local(dir: &Path, args: &[&str], input: &str, limit: Duration) -> io::Result<String> {
    let mut command = command(dir, args);
    command.env("GIT_NO_LAZY_FETCH", "1");
    // Git gives this variable precedence over the context in patch arguments.
    command.env_remove("GIT_DIFF_OPTS");
    said("git", &run(command, input, limit)?)
}

/// Run Git in this folder and return what it printed. No network, no questions.
pub fn git(dir: &Path, args: &[&str]) -> io::Result<String> {
    Ok(local(dir, args, "", USUAL)?.trim_end().to_owned())
}

/// The same, but every byte counts.
pub fn git_exact(dir: &Path, args: &[&str]) -> io::Result<String> {
    local(dir, args, "", USUAL)
}

/// The same for a question with a long list, inside a hook that has to be quick.
pub fn git_quick(dir: &Path, args: &[&str], input: &str) -> io::Result<String> {
    local(dir, args, input, Duration::from_secs(1))
}

/// Make a commit, signed if the user signs.
pub fn commit(dir: &Path, tree: &str, parents: &[&str], text: &str) -> io::Result<String> {
    // The text can be too long for an argument.
    let mut args = vec!["commit-tree", tree, "-F", "-"];
    args.extend(parents.iter().flat_map(|parent| ["-p", parent]));
    let signs = git(dir, &["config", "--type=bool", "commit.gpgSign"]);
    if signs.is_ok_and(|answer| answer == "true") {
        args.push("-S");
    }
    let made = local(dir, &args, &format!("{text}\n"), USUAL)?;
    Ok(made.trim_end().to_owned())
}

/// This branch with one file as it should be. Says which commit that is. No
/// working folder is involved, so nothing of the user can get in, and the branch
/// itself stays where it is. `scratch` is a free place for a file.
pub fn with(
    dir: &Path,
    branch: &str,
    file: (&str, &str),
    text: &str,
    scratch: &Path,
) -> io::Result<String> {
    let (path, data) = file;
    let head = git(dir, &["rev-parse", "--verify", branch])?;
    let blob = local(dir, &["hash-object", "-w", "--stdin"], data, USUAL)?;
    let index = |args: &[&str]| {
        let mut command = command(dir, args);
        command.env("GIT_INDEX_FILE", scratch);
        said("git", &run(command, "", USUAL)?)
    };
    let entry = format!("100644,{},{path}", blob.trim_end());
    let tree = index(&["read-tree", &head])
        .and_then(|_| index(&["update-index", "--add", "--cacheinfo", &entry]))
        .and_then(|_| index(&["write-tree"]));
    let _ = std::fs::remove_file(scratch);
    let tree = tree?.trim_end().to_owned();
    if tree == git(dir, &["rev-parse", &format!("{head}^{{tree}}")])? {
        return Ok(head);
    }
    commit(dir, &tree, &[&head], text)
}

/// The files that Git can't bring together by itself if both of these are merged.
/// Git before 2.38 can't tell.
pub fn collisions(dir: &Path, one: &str, other: &str) -> Vec<String> {
    let mut args = vec!["merge-tree", "--write-tree", "--name-only", "--no-messages"];
    args.extend([one, other]);
    match run(command(dir, &args), "", USUAL) {
        // Every other code is a failure. The first line is the result.
        Ok(out) if out.status.code() == Some(1) => {
            let said = String::from_utf8_lossy(&out.stdout);
            said.lines().skip(1).map(str::to_owned).collect()
        }
        _ => Vec::new(),
    }
}

/// Anything that may talk to the server. It can also start the project's hooks.
pub fn git_far(dir: &Path, args: &[&str], limit: Duration) -> io::Result<String> {
    let out = run(command(dir, args), "", limit)?;
    Ok(said("git", &out)?.trim_end().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn nothing_waits_for_ever_and_long_texts_pass() {
        let mut slow = Command::new("sleep");
        slow.arg("30");
        let start = Instant::now();
        let error = run(slow, "", Duration::from_millis(50)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(start.elapsed() < Duration::from_secs(5));
        let long = "a line of text\n".repeat(100_000);
        let out = run(Command::new("cat"), &long, USUAL).unwrap();
        assert_eq!(said("cat", &out).unwrap(), long);
    }
}
