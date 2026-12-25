# How it is built

One small Rust program does everything that must be exact. It runs no model, no
test and no code of the project. Only `fix start`, `fix ship`, `upgrade` and the status line
talk to a server, through the user's own `git` and `gh`. The status line never waits for the
answer: a process of its own asks, at most once a minute, and writes it down.

The session's own agent does the rest: it starts the fix agent and the check agent,
which are part of the plugin, with the texts that the program gives it. A hook at the
end of these two agents stores what they said. So the program knows a verdict from the
host and not only from the session.

| File | Job |
| --- | --- |
| [`src/list.rs`](../src/list.rs) | What the list looks like: IDs, order, tags. Text in, text out |
| [`src/merge.rs`](../src/merge.rs) | Two versions of the list become one, entry by entry |
| [`src/store.rs`](../src/store.rs) | The only place that writes a file: lock, change, swap |
| [`src/project.rs`](../src/project.rs) | Which project is this, and where is its list |
| [`src/git.rs`](../src/git.rs) | Asks Git, with a time limit |
| [`src/commands.rs`](../src/commands.rs) | Everything that changes the list, and what each step answers |
| [`src/observe.rs`](../src/observe.rs) | Turns what an agent typed into a place and a description |
| [`src/folders.rs`](../src/folders.rs) | Shortens paths, so that nothing names the user's folders |
| [`src/show.rs`](../src/show.rs) | The list for reading, and JSON for scripts |
| [`src/counter.rs`](../src/counter.rs), [`src/pulls.rs`](../src/pulls.rs) | The status line, and what became of the pull requests |
| [`src/hook.rs`](../src/hook.rs) | What a session hears without asking |
| [`src/kept.rs`](../src/kept.rs) | Safety copy for branches that disappear |
| [`src/answers.rs`](../src/answers.rs) | What the user has answered in this clone |
| [`src/settings.rs`](../src/settings.rs) | The user's choices |
| [`src/fix.rs`](../src/fix.rs), [`src/brief.rs`](../src/brief.rs) | The order of a fix, and the texts for the agents |
| [`src/work.rs`](../src/work.rs) | What is known about one fix: its copies, stage and verdicts |
| [`src/upgrade.rs`](../src/upgrade.rs) | What version 3 left behind, and the message after the update |
| [`src/ship.rs`](../src/ship.rs), [`src/careful.rs`](../src/careful.rs) | The pull request, and which changes always wait for the user |
| [`src/calm.rs`](../src/calm.rs) | Text for GitHub that sends nobody a message and closes no issue |
| [`agents`](../agents), [`skills`](../skills) | What the two agents and the session are told |
| [`reader`](../reader) | Reads the line format, also what version 3 wrote. |
| [`help.md`](../help.md), [`package.py`](../package.py), [`launcher.sh`](../launcher.sh) | The plugin around the program |
| [`directory.py`](../directory.py), [`directory`](../directory) | The edition for the plugin directory of ChatGPT and Codex: the same program and texts, without hooks |
| [`examples/gh.rs`](../examples/gh.rs) | Plays GitHub in the tests |

The line format is the one of 3.x ([`format-spec.md`](format-spec.md)).

## One plugin for every computer

| Kind | Made on |
| --- | --- |
| `mac-arm64`, `mac-x64` | Mac |
| `linux-x64`, `linux-arm64` | Linux, without a system library, so it starts on every distribution |
| `windows-x64` | Windows. It also runs on Windows for ARM |

[`programs.yml`](../.github/workflows/programs.yml) builds and tests each one on
its own system and then starts the plugin with all of them inside. In the plugin,
`bin/found-issues` is a small script that picks the program for the computer. Windows
finds `bin/found-issues.exe` next to it under the same name, so the hooks and the texts
are the same everywhere. One folder also serves all hosts: Claude Code, Codex and
Antigravity each read their own manifest and hook file. Only Claude Code takes the two agents from
the plugin. In the others a new subagent gets the order to read its guide in `agents/`.

## A release

A new version in `Cargo.toml` on `main` starts [`release.yml`](../.github/workflows/release.yml).
It builds and tests everything once more, puts the plugin together and makes it the next commit
of the branch [`plugin`](https://github.com/AltDoug/found-issues/tree/plugin), which holds
nothing else ([`publish.bash`](../publish.bash)). The
[marketplace](https://github.com/AltDoug/claude-plugins) points to that branch, so people get
the new version with their next update. The tag and the release with the zip files come last.
The one for OpenAI's directory has to be uploaded there by hand.

So `main` holds the source and no built files, and what people get was built by GitHub.
