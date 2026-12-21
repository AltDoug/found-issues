//! Rebuild independent copies of the reviewed commit without checkout hooks,
//! repository filters, credentials, the index, untracked files or a .git dir.
use crate::{project, review::Candidate, storage};
use rustix::fs::{mkdirat, open, openat, Mode, OFlags};
use rustix::io::Errno;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::{symlink, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

const MAX_BYTES: usize = 64 * 1024 * 1024;
const MAX_FILES: usize = 10000;

fn invalid() -> io::Error {
    io::Error::other("unsupported snapshot")
}

pub struct Scratch(pub PathBuf, pub(super) File);

pub(super) fn same_file(handle: &File, path: &Path) -> io::Result<()> {
    let a = handle.metadata()?;
    let b = path.symlink_metadata()?;
    if (a.dev(), a.ino()) != (b.dev(), b.ino()) {
        return Err(invalid());
    }
    Ok(())
}

const DIRECTORY: OFlags = OFlags::DIRECTORY
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

impl Scratch {
    pub fn new(requested: Option<&Path>) -> Result<Self, &'static str> {
        Self::create(requested).map_err(|_| {
            "Cannot create a private copy. Use --scratch with an existing writable directory you own (0700) outside Git."
        })
    }

    pub(super) fn parent(requested: Option<&Path>) -> io::Result<(PathBuf, File)> {
        let parent = requested
            .map(Path::to_owned)
            .unwrap_or_else(env::temp_dir)
            .canonicalize()?;
        let handle = File::from(open(&parent, DIRECTORY, Mode::empty())?);
        if let Some(dir) = requested {
            same_file(&handle, dir)?;
            let info = handle.metadata()?;
            if info.uid() != rustix::process::geteuid().as_raw() || info.mode() & 0o7777 != 0o700 {
                return Err(invalid());
            }
        }
        if storage::boundary(&parent)?.is_some() {
            return Err(invalid());
        }
        // A bare or separate Git directory has no enclosing .git marker.
        for dir in parent.ancestors() {
            if dir.join("HEAD").try_exists()?
                && (dir.join("objects").try_exists()? || dir.join("commondir").try_exists()?)
            {
                return Err(invalid());
            }
        }
        same_file(&handle, &parent)?;
        Ok((parent, handle))
    }

    pub(super) fn create(requested: Option<&Path>) -> io::Result<Self> {
        let (parent, handle) = Self::parent(requested)?;
        for index in 0..64 {
            let name = format!("found-issues-{}-{index}", std::process::id());
            match mkdirat(&handle, &name, Mode::from_raw_mode(0o700)) {
                Ok(()) => {
                    let child = openat(&handle, &name, DIRECTORY, Mode::empty())?;
                    let tmp = Self(parent.join(name), child.into());
                    same_file(&tmp.1, &tmp.0)?;
                    return Ok(tmp);
                }
                Err(Errno::EXIST) => (),
                Err(e) => return Err(e.into()),
            }
        }
        Err(invalid())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if same_file(&self.1, &self.0).is_ok() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

// A cooperating process in any linked worktree must finish first. The lock
// lives on an existing directory handle and leaves no stale lock file behind.
pub fn lock(root: &Path) -> io::Result<File> {
    let out = project::command(root, &["rev-parse", "--git-common-dir"]).output()?;
    let name = std::str::from_utf8(&out.stdout)
        .ok()
        .and_then(|s| s.strip_suffix('\n'))
        .filter(|s| out.status.success() && !s.is_empty() && !s.contains('\n'))
        .ok_or_else(invalid)?;
    let dir = File::open(root.join(name))?;
    if !dir.metadata()?.is_dir() {
        return Err(invalid());
    }
    dir.try_lock()?;
    Ok(dir)
}

struct Blob {
    path: String,
    mode: u32,
    data: Vec<u8>,
}

pub struct Snapshot(Vec<Blob>);

impl Blob {
    fn content<'a>(&'a self, change: Option<(&str, &'a [u8])>) -> &'a [u8] {
        change
            .filter(|(p, _)| *p == self.path)
            .map_or(&self.data, |(_, data)| data)
    }
}

fn utf8(data: &[u8]) -> io::Result<&str> {
    std::str::from_utf8(data).map_err(|_| invalid())
}

impl Snapshot {
    pub fn read(candidate: &Candidate) -> io::Result<Self> {
        let root = &candidate.root;
        let list =
            project::command(root, &["ls-tree", "-rlz", &candidate.head, "--", "."]).output()?;
        if !list.status.success() || !list.stdout.ends_with(&[0]) {
            return Err(invalid());
        }
        let tree = utf8(&list.stdout)?;
        let mut git = project::command(root, &["cat-file", "--batch"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let result = load(
            tree,
            git.stdin.take().unwrap(),
            BufReader::new(git.stdout.take().unwrap()),
        );
        if !git.wait()?.success() {
            return Err(invalid());
        }
        let snapshot = result?;
        snapshot.target(&candidate.path)?;
        Ok(snapshot)
    }

    fn target(&self, path: &str) -> io::Result<&Blob> {
        self.0
            .iter()
            .find(|b| b.path == path && b.mode != 0)
            .ok_or_else(invalid)
    }

    pub fn has_python_cache(&self) -> bool {
        self.0.iter().any(|b| {
            b.path
                .split('/')
                .any(|part| part.eq_ignore_ascii_case("__pycache__"))
        })
    }

    pub fn has_python_target(&self, dir: &Path, name: &str) -> bool {
        // A local namespace directory can lose to an installed package.
        // Require regular packages up to the module. After that unittest
        // can select classes (including nested classes) and methods.
        let committed =
            |path: &str| self.0.iter().any(|b| b.path == path) && dir.join(path).is_file();
        let file = name.strip_suffix(".py");
        let path = file.unwrap_or(name).replace('.', "/");
        if !project::relative(&path) {
            return false;
        }
        let mut prefix = String::new();
        for part in path.split('/') {
            prefix.push_str(part);
            if committed(&format!("{prefix}.py")) {
                return file.is_none_or(|p| p == prefix);
            }
            prefix.push('/');
            if !committed(&format!("{prefix}__init__.py")) {
                return false;
            }
        }
        file.is_none()
    }

    pub fn materialize(&self, root: &Path, change: Option<(&str, &[u8])>) -> io::Result<()> {
        fs::create_dir(root)?;
        // Only create links after all writes. A link cannot redirect a write,
        // even on a filesystem that aliases multiple spellings of a path.
        for b in self.0.iter().filter(|b| b.mode != 0) {
            write(&root.join(&b.path), b.mode, b.content(change))?;
        }
        let links: Vec<_> = self.0.iter().filter(|b| b.mode == 0).collect();
        for b in &links {
            let path = root.join(&b.path);
            let parent = path.parent().ok_or_else(invalid)?;
            fs::create_dir_all(parent)?;
        }
        for b in &links {
            let target = Path::new(utf8(&b.data)?);
            check_link(&b.path, target)?;
            symlink(target, root.join(&b.path))?;
        }
        // Only after all links exist, resolve chains in either tree order.
        // No test runs on escaping, missing or cyclic targets.
        for b in links {
            if !root.join(&b.path).canonicalize()?.starts_with(root) {
                return Err(invalid());
            }
        }
        Ok(())
    }

    pub fn check_files(&self, root: &Path, change: Option<(&str, &[u8])>) -> io::Result<()> {
        let mut buffer = Vec::new();
        for b in &self.0 {
            let path = root.join(&b.path);
            if b.mode == 0 {
                if fs::read_link(path)?.as_os_str().as_encoded_bytes() != b.data {
                    return Err(invalid());
                }
                continue;
            }
            let file = storage::open(root, &path, storage::Access::Read)?;
            let expected = b.content(change);
            if file.metadata()?.permissions().mode() & 0o700 != b.mode {
                return Err(invalid());
            }
            buffer.clear();
            file.take(expected.len() as u64 + 1)
                .read_to_end(&mut buffer)?;
            if buffer != expected {
                return Err(invalid());
            }
        }
        Ok(())
    }

    pub fn apply(
        &self,
        issue: &Candidate,
        file: &Path,
        checkout: &Path,
        needs_proof: bool,
    ) -> io::Result<(Vec<u8>, Option<String>)> {
        let source = utf8(&self.target(&issue.path)?.data)?;
        let input = external_input(file, checkout, needs_proof)?;
        let Edit { old, new, proof } = serde_json::from_str(&input)?;
        if proof.is_some() != needs_proof
            || old.trim().is_empty()
            || old == new
            || new.contains('\0')
            || new.contains(project::unsafe_character)
        {
            return Err(invalid());
        }
        let index = source.find(&old).ok_or_else(invalid)?;
        // Check overlapping matches too. Including more context disambiguates
        // repeated lines without granting a second edit or a different file.
        let next = index + old.chars().next().ok_or_else(invalid)?.len_utf8();
        if source[next..].contains(&old) {
            return Err(invalid());
        }
        let changed = source.replacen(&old, &new, 1);
        if changed.is_empty() || changed.len() > 8 * 1024 * 1024 {
            return Err(invalid());
        }
        Ok((changed.into_bytes(), proof))
    }

    pub fn patch(
        &self,
        issue: &Candidate,
        label: &str,
        proposal: &[u8],
        tmp: &Scratch,
    ) -> io::Result<String> {
        let b = self.target(&issue.path)?;
        if proposal == b.data {
            return Err(invalid());
        }
        let a = format!("a/{label}");
        let z = format!("b/{label}");
        write(&tmp.0.join(&a), b.mode, &b.data)?;
        write(&tmp.0.join(&z), b.mode, proposal)?;
        let out = patch_git(&tmp.0)
            .args([
                "diff",
                "--no-index",
                "--unified=3",
                "--no-prefix",
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
                "--",
                &a,
                &z,
            ])
            .output()?;
        let patch = utf8(&out.stdout)?;
        if out.status.code() != Some(1)
            || patch.len() > 65536
            || localized(patch, &issue.lines) != Some(true)
            || patch.contains(project::unsafe_character)
        {
            return Err(invalid());
        }
        // Replay in the throwaway original, never in the caller's checkout.
        let file = tmp.0.join("proposal.diff");
        write(&file, 0o600, &out.stdout)?;
        let replay = patch_git(&tmp.0.join("a"))
            .args(["apply", "--whitespace=nowarn"])
            .arg(file)
            .output()?;
        if !replay.status.success() || fs::read(tmp.0.join(a))? != proposal {
            return Err(invalid());
        }
        Ok(patch.into())
    }
}

// User diff preferences, attributes and line-ending conversion must not
// affect the exact bytes of the proposed patch.
fn patch_git(dir: &Path) -> Command {
    let mut git = project::command(dir, &[]);
    git.env_clear()
        .env("PATH", env::var_os("PATH").unwrap_or_default())
        .env("HOME", dir)
        .env("TMPDIR", dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_ATTR_NOSYSTEM", "1")
        .args([
            "-c",
            "core.attributesFile=/dev/null",
            "-c",
            "core.autocrlf=false",
        ]);
    git
}

// Inspect the actual changed lines, not the extent of the JSON replacement.
// Even a single hunk can conceal two unrelated changes separated by context.
fn localized(patch: &str, cited: &std::ops::RangeInclusive<u64>) -> Option<bool> {
    let (_, hunk) = patch.split_once("\n@@ -")?;
    let mut lines = hunk.lines();
    let mut old: u64 = lines.next()?.split([',', ' ']).next()?.parse().ok()?;
    let mut first = None;
    let mut finished = false;
    for line in lines {
        match line.as_bytes().first()? {
            b' ' if first.is_none() => old += 1,
            b' ' => finished = true,
            b'-' | b'+' if !finished => {
                first.get_or_insert(old);
                old += u64::from(line.starts_with('-'));
            }
            b'\\' if line == "\\ No newline at end of file" => (),
            _ => return None,
        }
    }
    let start = first?;
    if old == start {
        return Some(cited.contains(&start) || cited.contains(&start.saturating_sub(1)));
    }
    Some(start <= *cited.end() && old > *cited.start())
}

pub(super) fn write(path: &Path, mode: u32, data: &[u8]) -> io::Result<()> {
    fs::create_dir_all(path.parent().ok_or_else(invalid)?)?;
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(path)?
        .write_all(data)
}

fn check_link(name: &str, target: &Path) -> io::Result<()> {
    let mut depth = name.split('/').count() - 1;
    for part in target.components() {
        match part {
            Component::Normal(_) => depth += 1,
            Component::CurDir => (),
            Component::ParentDir if depth > 0 => depth -= 1,
            _ => return Err(invalid()),
        }
    }
    Ok(())
}

fn load(list: &str, mut input: impl Write, mut output: impl BufRead) -> io::Result<Snapshot> {
    let mut files = Vec::new();
    let mut remaining = MAX_BYTES;
    for row in list.split_terminator('\0') {
        let (head, path) = row.split_once('\t').ok_or_else(invalid)?;
        if !project::relative(path) || project::private(path) || files.len() >= MAX_FILES {
            return Err(invalid());
        }
        let fields: Vec<_> = head.split_ascii_whitespace().collect();
        let [mode, "blob", oid, size] = fields.as_slice() else {
            return Err(invalid());
        };
        let mode = match *mode {
            "100644" => 0o600,
            "100755" => 0o700,
            "120000" => 0,
            _ => return Err(invalid()),
        };
        let size: usize = size.parse().map_err(|_| invalid())?;
        remaining = remaining.checked_sub(size).ok_or_else(invalid)?;
        writeln!(input, "{oid}")?;
        let mut header = String::new();
        output.read_line(&mut header)?;
        if header != format!("{oid} blob {size}\n") {
            return Err(invalid());
        }
        let mut data = vec![0; size];
        output.read_exact(&mut data)?;
        let mut delimiter = [0];
        output.read_exact(&mut delimiter)?;
        if delimiter[0] != b'\n' {
            return Err(invalid());
        }
        files.push(Blob {
            path: path.into(),
            mode,
            data,
        });
    }
    Ok(Snapshot(files))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    old: String,
    new: String,
    proof: Option<String>,
}

pub(super) fn external_input(path: &Path, checkout: &Path, private: bool) -> io::Result<String> {
    if !path.is_absolute() || path.canonicalize()?.starts_with(checkout) {
        return Err(invalid());
    }
    let parent = path.parent().ok_or_else(invalid)?.canonicalize()?;
    if storage::boundary(&parent)?.is_some() {
        return Err(invalid());
    }
    let name = path.file_name().ok_or_else(invalid)?;
    let file = storage::open(&parent, &parent.join(name), storage::Access::Read)?;
    if private {
        let owner = rustix::process::geteuid().as_raw();
        let folder = parent.metadata()?;
        if folder.uid() != owner || folder.mode() & 0o077 != 0 || file.metadata()?.uid() != owner {
            return Err(invalid());
        }
    }
    storage::contents(&file, 65536)
}
