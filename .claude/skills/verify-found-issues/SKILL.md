---
name: verify-found-issues
description: "Build, check, drive and prove Found Issues (a small Rust program, agent hooks and texts for agents) in throwaway sandboxes. Use when verifying or running a change to src, agents, skills or the packaging in found-issues, or asked what one of its commands, hooks or features is called."
---

# Verify Found Issues

What a user gets is the plugin: the program behind `bin/found-issues`, its hooks (JSON on stdin) and the texts for the session and the two helper agents. Passing tests is CI's job. Verifying means making the plugin from this checkout, using it in a real scratch repository and reading what it printed and wrote.

## Never

- **Never run this checkout against a real project's list**, this repository's `docs/found-issues.md` included. Drive only through `scripts/fi-sandbox.sh`.
- **Never touch `~/.claude`, `~/.codex` or `~/.config/found-issues`.** `upgrade` and `settings --everywhere` write there: sandbox only.
- **Never call real GitHub or a model.** In the sandbox `gh` is the stand-in `examples/gh.rs`, and `claude`, `codex` and `agy` refuse.
- **Never trust the bare command `found-issues` on your own PATH.** It is the installed plugin, not your change.

## Launch

```bash
bash build.bash --bins --example gh
.claude/skills/verify-found-issues/scripts/fi-sandbox.sh new my-check --keep
```

`new` makes a temp `HOME`, the plugin from this checkout and a scratch repository. It prints `SB=` (the sandbox) and `EVIDENCE=` (where proof is kept). `--github` adds a fake `github.com/fi-sandbox/demo` origin, `--local` leaves Git out. `--keep` records the sandbox under its name, so that every later command can use it.

The scratch repository holds `src/app.sh` and `src/util.py` (`return a / b` on line 2), committed on `main`. It has no list until you record something.

## Doctor

Read-only. Run it before the first drive and after any result that surprises you. It checks that the sandbox runs the plugin of this checkout, that nothing real is in reach and that no variable of your session leaked in. Usable = it ends with `DOCTOR: ok`. Otherwise a `FAIL` line names what is wrong.

```bash
.claude/skills/verify-found-issues/scripts/fi-sandbox.sh doctor my-check
```

## Drive

**A command.** One quoted argument, run by `bash -c` inside the scratch repository. Each call is a fresh shell.

```bash
.claude/skills/verify-found-issues/scripts/fi-sandbox.sh run my-check "found-issues log 'src/util.py:2 — divide has no zero check'"
.claude/skills/verify-found-issues/scripts/fi-sandbox.sh has my-check 'Recorded '
```

**A hook.** All go through `found-issues hook`, with the payload of the host on stdin. `hook codex` and `hook agy` answer for the other hosts.

```bash
.claude/skills/verify-found-issues/scripts/fi-sandbox.sh run my-check 'found-issues hook <<<"{\"hook_event_name\":\"SessionStart\",\"source\":\"startup\",\"cwd\":\"$REPO\"}"'
```

**Silence is ambiguous.** A hook prints nothing when it has nothing to say and also when something is wrong. Run a control that should answer.

**GitHub.** The stand-in answers from `shims/answers` in the sandbox (JSON, for example `{"pr view": "OPEN"}`) and writes each call to `shims/calls`. Without an answer it says 404.

**Checking.** Assert after each `run`. The checks read its output or a file, print `check ok:` or `CHECK FAILED:`, and exit 1.

| Check | Passes when |
|---|---|
| `has SB 'text' [file]` / `lacks SB 'text' [file]` | the text is there / is not (a missing file fails both) |
| `match SB 'regex' [file]` / `count SB N 'text' [file]` | a line matches / exactly N lines hold the text |
| `is SB 'whole output'` | the output is exactly that |
| `rc SB N` / `silent SB` | the exit code was N / exit 0 and no output |
| `exists SB file` / `executable SB file` / `gone SB file` | the file is there / can be run / is not there |

For a command meant to fail: `... run SB 'cmd' || true`, then `rc SB 2` and `has SB 'the message'`.

## Evidence

Everything goes to `.verify/evidence/DATE-NAME/` (ignored by Git): `transcript.txt` with every command, output, exit code and verdict. `snap my-check LABEL` copies the list, the Git state and the calls to GitHub. Proof is the real command, its output **and** what it wrote.

## Cleanup

```bash
.claude/skills/verify-found-issues/scripts/fi-sandbox.sh rm my-check
```

It deletes that sandbox only, never the evidence. Remove only sandboxes you made.

## Helpers

| Helper | Call |
|---|---|
| `scripts/fi-sandbox.sh` | `new NAME [--github or --local] [--keep]`, `doctor [SB]`, `run SB 'cmd'`, `snap SB LABEL`, `rm SB`, the checks above, and `help` |

## Features

`features/README.md` lists them. With the `verification-kit` skill installed, its `scripts/kit_check.py .claude/skills/verify-found-issues --for-diff origin/main` names the features a change touches, and `--run list` runs one. Without it, copy a whole block into a script file outside the repository and run it with `bash` from the repository root. It must exit 0.

## Not driveable here

- **What models do with the texts** in `agents/` and `skills/`. That needs real runs, see `evals/`.
- **Hooks as the host fires them,** and approving them in Codex (`/hooks`). That needs a session with the plugin.
- **Real GitHub.** The stand-in answers instead.
- **Windows.** Run `check.bash` in Git Bash there. CI does it for each change.

## Keeping this kit true

- You drove a feature and it works: date it. With the `verification-kit` skill installed, its `scripts/kit_check.py <this folder> --run <feature> --stamp` runs the blocks under the feature's `## Driving it` and writes the date. Without the skill, save each of those blocks to a temporary file outside the repository, run it with `bash <file>` from the repository root, and when every one exits 0 set `proven:` to today's date yourself.
- The kit was wrong or out of date: fix it in the same pull request as your change. A block you edit has to run again before its date means anything.
- You added a user-facing feature: add its file and its line in `features/README.md`.
