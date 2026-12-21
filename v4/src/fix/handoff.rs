//! Put the exact replayed bytes in a new private file, never a model's
//! transcription of a diff. A failed check must not leave a proposed patch.
use super::workspace::{same_file, Workspace};
use crate::project;
use rustix::fs::{linkat, openat, statat, AtFlags, Mode, OFlags};
use rustix::io::Errno;
use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

pub(super) struct Destination<'a> {
    pub path: &'a Path,
    workspace: &'a Workspace,
}

impl<'a> Destination<'a> {
    pub fn prepare(path: &'a Path, workspace: &'a Workspace) -> io::Result<Self> {
        let bad = io::ErrorKind::InvalidInput;
        let name = path.file_name().ok_or(bad)?;
        if path
            .components()
            .any(|c| c == std::path::Component::ParentDir)
            || !path
                .as_os_str()
                .as_encoded_bytes()
                .ends_with(name.as_encoded_bytes())
            || path.extension().is_none_or(|ext| ext != "patch")
            || path.to_str().is_none_or(|s| {
                s.contains(project::unsafe_character) || s.chars().any(char::is_control)
            })
        {
            return Err(bad.into());
        }
        let parent = &workspace.handle;
        same_file(parent, path.parent().ok_or(bad)?)?;
        if !matches!(
            statat(parent, name, AtFlags::SYMLINK_NOFOLLOW),
            Err(Errno::NOENT)
        ) {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        Ok(Self { path, workspace })
    }

    pub fn publish(&self, bytes: &[u8]) -> io::Result<()> {
        let dir = self.path.parent().unwrap();
        let parent = &self.workspace.handle;
        same_file(parent, dir)?;
        let scratch = self.workspace.create().map_err(io::Error::other)?;
        let mut tmp = File::from(openat(
            &scratch.1,
            "verified",
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC,
            Mode::from_raw_mode(0o600),
        )?);
        tmp.write_all(bytes)?;
        tmp.sync_all()?;
        same_file(parent, dir)?;
        // One atomic link in the original directory. Even a file created by
        // the tests after preflight wins. Never truncate or follow it.
        linkat(
            &scratch.1,
            "verified",
            parent,
            self.path.file_name().unwrap(),
            AtFlags::empty(),
        )?;
        same_file(parent, dir)?;
        same_file(&tmp, self.path)
    }
}
