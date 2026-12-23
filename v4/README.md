# Found Issues 4.0 (in development)

This folder holds the next version. The released plugin is still 3.x and lives
in the rest of this repository. Read the
[design](../docs/superpowers/specs/2026-12-22-found-issues-4-design.md) first:
it says what 4.0 does, why, and which measurements it rests on.

## State

| Step | |
| --- | --- |
| 1. Recording, closing, merging, start text and hooks | here |
| 2. Fix and check agents, their settings | here |
| 3. Windows and the other builds | here |
| 4. Coming from 3.x, help and README | here. The parts of 3.x go away with the release |
| 5. All checks again, then a week of real use | next |

## Try it

You need Rust 1.89 or newer, Git and Python 3.9 or newer. This builds the program,
runs all checks and makes a plugin in a new folder.

```bash
export CARGO_TARGET_DIR="$PWD/v4/target"
bash v4/check.bash
python3 v4/package.py v4/target/release/found-issues /tmp/found-issues-try
claude --plugin-dir /tmp/found-issues-try/plugins/found-issues
```

Don't use it together with 3.x in the same session. Both write the same list.

## One plugin for every computer

| Kind | Made on |
| --- | --- |
| `mac-arm64`, `mac-x64` | Mac |
| `linux-x64`, `linux-arm64` | Linux, without a system library, so it starts on every distribution |
| `windows-x64` | Windows. It also runs on Windows for ARM |

[`v4-programs.yml`](../.github/workflows/v4-programs.yml) builds and tests each one on
its own system and then starts the plugin with all of them inside. In the plugin,
`bin/found-issues` is a small script that picks the program for the computer. Windows
finds `bin/found-issues.exe` next to it under the same name, so the hooks and the texts
are the same everywhere. One folder also serves all hosts: Claude Code, Codex and
Antigravity each read their own manifest and hook file.

## How it is built

One small Rust program does everything that must be exact. It runs no model, no
test and no code of the project. Only `fix start` and `fix ship` talk to a server,
through the user's own `git` and `gh`.

The session's own agent does the rest: it starts the fix agent and the check agent,
which are part of the plugin, with the texts that the program gives it. A hook at the
end of these two agents stores what they said. So the program knows a verdict from the
host and not only from the session.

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
| [`src/fix.rs`](src/fix.rs), [`src/brief.rs`](src/brief.rs) | The order of a fix, and the texts for the agents |
| [`src/work.rs`](src/work.rs) | What is known about one fix: its copies, stage and verdicts |
| [`src/upgrade.rs`](src/upgrade.rs) | What 3.x left behind, and the message after the update |
| [`src/ship.rs`](src/ship.rs), [`src/careful.rs`](src/careful.rs) | The pull request, and which changes always wait for the user |
| [`agents`](agents), [`skills`](skills) | What the two agents and the session are told |
| [`reader`](reader) | Reads the 3.x line format. Compared with the 3.x reader in [`evals/reader`](../evals/reader) |
| [`help.md`](help.md), [`package.py`](package.py), [`launcher.sh`](launcher.sh) | The plugin around the program |
| [`examples/gh.rs`](examples/gh.rs) | Plays GitHub in the tests |

The line format is the one of 3.x ([`docs/format-spec.md`](../docs/format-spec.md)).
