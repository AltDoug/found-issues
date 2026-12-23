# Found Issues 4.0, step 1: the core

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** One small program that records, shows, closes and merges issues on Mac, Linux and
Windows, plus the hooks that bring it into a session.

**Architecture:** Pure text functions decide what the list looks like. One storage function
applies them to a file under a lock and swaps the file in one move. Everything else (project
lookup, settings, safety copy, hooks) uses these two.

**Tech Stack:** Rust 1.89, `reader` (own crate), `serde_json`, `time`, `same-file`. Tests in
Rust for text rules, black-box tests in Python `unittest`.

**Spec:** `docs/superpowers/specs/2026-12-22-found-issues-4-design.md`

## Global constraints

- Same file and line format as 3.x (`docs/format-spec.md`). A closed entry carries `(verified: ai|review)`.
- The program runs no model, no test and no project code, and uses no network.
- A hook never blocks work: any error means no output and exit code 0. No text from the list goes into a hook reply.
- Start text under 150 tokens. No runtime dependency besides Git. No Unix-only calls in the core.
- The list always wins over the safety copy. A closed entry never comes back.

## Review focus

1. Two sessions record at the same moment: both entries are there, the file is valid.
2. The Git folder can't be written (Codex sandbox): recording still works, only the safety copy is skipped.
3. The list has a merge conflict: nothing is written until `merge`, and `merge` loses no entry.
4. A path is given from a subfolder, as an absolute path or with a line past the end: stored correctly or refused with the reason.
5. The list is a link to a file outside the project: refused, the target stays unchanged.

## Files

| File (`v4/src`) | Job |
| --- | --- |
| `store.rs` | `read(path)`, `update(path, first, change)`: lock, read, change, swap |
| `list.rs` | IDs, order, status changes, double entries, conflicts. Text in, text out |
| `project.rs` | Find the project, its shared Git folder, its list. Run Git |
| `settings.rs` | The stored choices, for all projects and for one |
| `name.rs` | What to type for this program when an older one has the same name |
| `kept.rs` | Safety copy of new entries |
| `observe.rs` | Turn what the agent typed into place and text |
| `commands.rs` | `log`, `close`, `reopen`, `later`, `ask`, `answer`, `merge`, `restore`, `forget` |
| `show.rs` | `list`, `show` |
| `hook.rs` | Session start, subagent start, after a commit |

Removed: `fix/`, `review.rs`, `reminders.rs`, `capture.rs`, `context.rs`, `storage.rs`,
`upgrade.rs`, `doctor.rs` (both come back in step 4 for people who leave 3.x), `v4/pilot`,
`evals/repairs`, `evals/tracking`, `evals/mined/trial.py`, the archive builder (step 3 makes
one package for all systems) and their tests.

### Task 1: Storage

- `store::read(&Path) -> io::Result<String>`: a missing file is empty. Refuses links, folders, more than 32 MiB and text that isn't UTF-8.
- `store::update<T>(&Path, first: &str, change: impl FnMut(&str) -> io::Result<(String, T)>) -> io::Result<T>`.
  Creates the folder and the file with `first` if needed. Waits up to 5 s for the lock. After it
  has the lock it checks that the name still belongs to the locked file (`same_file::Handle`),
  otherwise it starts over. Writes a temporary file beside it, keeps its permissions, then renames.
- [x] Tests: 8 threads × 25 additions give 200 entries. A failing `change` leaves the bytes as they were and no temporary file. A link is refused. Permissions stay.

### Task 2: The list

- ID: FNV-1a (64 bit) with a final mix over `date NUL place NUL text`, without tags. First character from
  `bcdfghjkmnpqrstvwxyz`, the next seven also from `23456789`. Shown with four characters, more
  if two entries need it. Commands accept three or more.
- `rows(&str) -> List { rows, conflicts }`, the same ID once, order of strength fixed, deferred, open.
- `insert(&str, raw) -> String`: after the last entry of the same path, otherwise after the last entry whose
  path sorts before it, otherwise before the first entry. Indented lines belong to the entry above.
- `mark(raw, status, drop: &[&str], add: &[(&str, &str)]) -> String`.
- `settle(&str) -> io::Result<Settled { text, conflicts, doubles }>`: keeps the lines of both sides, then one line per ID.
- [x] Tests: ID is the same after closing and after tags. CRLF and unknown lines stay byte for byte. Both sides closed a different entry: both are closed. Conflict styles merge, diff3 and longer markers. An unfinished conflict is refused.

### Task 3: Project, settings, safety copy

- `Project::find(&Path) -> io::Result<Project { root, shared: Option<PathBuf>, base, list, home: Home }>`
  with `Home::{Project, Private, Off}`. No process start. The nearest list between the folder and the
  Git root wins. Without Git: the folder itself, `.found-issues.md`.
- `found-issues.readonly` and `FOUND_ISSUES_READONLY` count as Off.
- Settings are JSON: `<config>/found-issues/settings.json` and `<shared Git folder>/found-issues/settings.json`.
  Changing the list copies open and later entries to the new place.
- Safety copy: `<shared Git folder>/found-issues/new.json`, items `{branch, line, gone}`.
- [x] Tests: worktrees share the private list and settings. A failed write of the safety copy doesn't stop `log`.
  An entry on a deleted branch is named after the default branch was fetched, not if it arrived.

### Task 4: Commands

- [x] Every command prints the ID with its text. `log` names up to three other open issues of the file.
  Same file and text: "Already recorded". Same text closed today: the new text gets "(again)".
- [x] `close` takes IDs or `file:line`, an optional reason, and `--by-user`, which critical and held entries need.
- [x] Text that contains a key or token is refused.

### Task 5: Hooks and package

- [x] SessionStart (not after resume), SubagentStart (not for read-only agents), PostToolUse with the
  two `if` rules on Claude Code. The commit reply names at most three issues by ID and place, and only those
  that were in the list before that commit.
- [x] Codex gets the full path of the program in the text.
- [x] New `skill.md`, `help.md`, `README.md` and verification kit page for the core.

### Task 6: Check and ship

- [ ] `bash v4/check.bash`, Linux in Docker, `cargo check` for Windows, one drive through the packaged
  plugin in Claude Code, an independent review with Opus, pull request. Close #334 with a pointer.
