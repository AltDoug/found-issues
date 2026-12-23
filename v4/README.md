# Found Issues 4.0 (in development)

This folder holds the next version. The released plugin is still 3.x and lives
in the rest of this repository. Read the
[design](../docs/superpowers/specs/2026-12-22-found-issues-4-design.md) first:
it says what 4.0 does, why, and which measurements it rests on.

## State

| Step | |
| --- | --- |
| 1. Recording, closing, merging, start text and hooks | here |
| 2. Fix and check agents, their settings | next |
| 3. Windows and the other builds | |
| 4. Coming from 3.x, help and README | |
| 5. All checks again, then a week of real use | |

## Try it

You need Rust 1.89 or newer, Git and Python 3.9 or newer. This builds the program,
runs all checks and makes a plugin in a new folder.

```bash
export CARGO_TARGET_DIR="$PWD/v4/target"
bash v4/check.bash
python3 v4/package.py claude v4/target/release/found-issues /tmp/found-issues-try
claude --plugin-dir /tmp/found-issues-try/plugins/found-issues
```

Don't use it together with 3.x in the same session. Both write the same list.

## How it is built

One small Rust program does everything that must be exact. It runs no model, no
test and no code of the project, and it uses no network.

| File | Job |
| --- | --- |
| [`src/list.rs`](src/list.rs) | What the list looks like: IDs, order, tags. Text in, text out |
| [`src/merge.rs`](src/merge.rs) | Two versions of the list become one, entry by entry |
| [`src/store.rs`](src/store.rs) | The only place that writes a file: lock, change, swap |
| [`src/project.rs`](src/project.rs) | Which project is this, and where is its list |
| [`src/git.rs`](src/git.rs) | Asks Git, with a time limit |
| [`src/commands.rs`](src/commands.rs) | Everything that changes the list, and what each step answers |
| [`src/observe.rs`](src/observe.rs) | Turns what an agent typed into a place and a description |
| [`src/show.rs`](src/show.rs) | The list for reading, and JSON for scripts |
| [`src/hook.rs`](src/hook.rs) | What a session hears without asking |
| [`src/kept.rs`](src/kept.rs) | Safety copy for branches that disappear |
| [`src/settings.rs`](src/settings.rs) | The user's choices |
| [`reader`](reader) | Reads the 3.x line format. Compared with the 3.x reader in [`evals/reader`](../evals/reader) |
| [`skill.md`](skill.md), [`help.md`](help.md), [`package.py`](package.py) | The plugin around the program |

The line format is the one of 3.x ([`docs/format-spec.md`](../docs/format-spec.md)).
