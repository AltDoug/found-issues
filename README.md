<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-lockup-dark.png">
    <img src="assets/brand/logo-lockup-light.png" alt="Found Issues" width="300">
  </picture>
</h1>

### A to-do list for the bugs your coding agent finds.

You ask for a date filter. Your agent spots a broken CSV export on the way. With
**Found Issues**, it finishes the filter and leaves a note about the export in
`docs/found-issues.md` for the next session.

The plugin shares one Markdown list across **Claude Code, Codex and Google Antigravity**.
Say “fix the export” and one agent writes a fix. A second agent checks it before you
get a pull request. Auto-fix and Auto-merge are off by default.

[Watch Claude Code hand a bug to Codex (32s)](https://github.com/user-attachments/assets/33529716-f7f1-4fe5-8688-62d5dbf7f1b8) · [Phone version](https://github.com/user-attachments/assets/7d8c9cf3-1a1c-4f4c-bc29-6397bb52c4f3) · [See a real fix in this repo](https://github.com/AltDoug/found-issues/pull/358)

[![tests](https://github.com/AltDoug/found-issues/actions/workflows/test.yml/badge.svg)](https://github.com/AltDoug/found-issues/actions/workflows/test.yml)
[![latest release](https://img.shields.io/github/v/release/AltDoug/found-issues?label=release&color=2b7433)](https://github.com/AltDoug/found-issues/releases/latest)
[![license: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[Install](#install) · [Try the list offline](#try-the-list-offline) · [Why?](#why) · [What it does](#what-it-does) · [Codex trial](evals/codex.md) · [Questions](#questions)

<p>
<picture>
  <source media="(max-width: 600px)" srcset="assets/readme/bugs-narrow.svg">
  <img width="100%" src="assets/readme/bugs.svg" alt="Two laptops. Without Found Issues: 60 noticed, none written down. The bugs walk off the screen, and the next session says that no known open problems are recorded. With Found Issues: 60 noticed, all written down. The bugs line up in a list and turn green one after the other: 60 fixed, ready to merge.">
</picture>
<br><sub>Counted with Claude Opus 5.6 and Sonnet 5.6 in 30 small tasks on each side, with two unrelated bugs next to each task.</sub>
</p>

## Install

**Claude Code.** Then start a new session.

```
/plugin marketplace add AltDoug/claude-plugins
/plugin install found-issues@altdoug-plugins
```

**Codex.** Then start a new session and approve the hooks with `/hooks`. Codex asks for
this again after each update.

```bash
codex plugin marketplace add AltDoug/claude-plugins
codex plugin add found-issues@altdoug-plugins
```

**Antigravity**, the Google agent that took over from Gemini CLI. Then start a new session.

```bash
git clone --depth 1 --branch plugin https://github.com/AltDoug/found-issues.git ~/.found-issues
agy plugin install ~/.found-issues
```

That's all, there is nothing to set up. It runs on Mac, Windows and Linux and needs Git, and for
pull requests the [GitHub command line](https://cli.github.com). Your agent can install it for
you: show it [AGENTS.md](AGENTS.md).

### What works where

| | Claude Code | Codex | Antigravity |
| --- | :---: | :---: | :---: |
| Writes bugs down | ✓ | ✓ | ✓ |
| New sessions know them | ✓ | ✓ | ✓ |
| Reminds after a commit | ✓ | ✓ | ✓ |
| Fixes and checks | ✓ | ✓ | ✓ |
| Auto-fix | ✓ | ✓ | ✓ |
| Auto-merge | ✓ | – | ✓ |
| Status line | ✓ | – | ✓ |

In Codex you merge yourself. It doesn't show the program which agent gave the verdict, and without
that nothing merges alone.

### Try the list offline

You can try the list without installing hooks or using a model. Download the regular
`found-issues-VERSION.zip` from the [latest release](https://github.com/AltDoug/found-issues/releases/latest).
Unzip it into a fresh folder **outside any Git repository**. Open a terminal there.
In Windows PowerShell use `./bin/found-issues.exe` for each command.

Suppose a two-night stay costs €15 in child fees when it should cost €30. Add a note.

```sh
./bin/found-issues log "Fee — €15 vs €30"
./bin/found-issues list
```

Run both again. You'll see `Already recorded` and still have **1 open**. Open
`.found-issues.md` in that folder to see the note. To mark it fixed, replace `ID` with
the short code next to the issue.

```sh
./bin/found-issues close ID
./bin/found-issues list --closed
```

Closing the note leaves the code alone. [See the original booking example](evals/codex.md).

## Why?

A good coding agent stays on its task. You asked for a date filter, so you don't want five
other files changed. But on the way it walks past a broken export, a wrong price and a failing
test. It says “that was there before my change” and goes on. When the session ends, nobody
knows about them any more.

This is not a mistake of one model. It is how agents are meant to work:

- **They are told to.** The instructions that OpenAI ships with Codex say: “Do not attempt to fix
  unrelated bugs or broken tests. It is not your responsibility to fix them. (You may mention
  them to the user in your final message though.)”
  [[source](https://github.com/openai/codex/blob/2cf2a6a844f1fc2ddd489c8a67fa8bc2f59a6f3d/codex-rs/protocol/src/prompts/base_instructions/default.md?plain=1#L138)]
- **They say it a lot, and rarely check.** In a study from October 2026, 367 stages of work ended
  with failing tests. In 87.5% of them the agent called the failure unrelated or older than its
  change. Only 7.2% of those had run the test on the old code first.
  [[FeatureArc](https://arxiv.org/abs/2610.37434)]
- **People notice.** “Claude Code reflexively dismisses test failures as "pre-existing" instead
  of investigating.” [[anthropics/claude-code#59293](https://github.com/anthropics/claude-code/issues/59293)]
- **The best models do it too.** We gave Claude Opus 5.6 and Sonnet 5.6 30 small tasks with two
  unrelated bugs next to each. They told us about all 60 and wrote down none. Asked later, all 30 new
  sessions answered that no open problems are known.

Better models don't solve this, because staying on the task is right. What is missing is a
place to put the rest. Found Issues is that place.

## What it does

<p>
<picture>
  <source media="(max-width: 600px)" srcset="assets/readme/story-narrow.png">
  <img width="100%" src="assets/readme/story.png" alt="Two conversations. Without Found Issues, forgotten by Thursday: on Monday you ask for a date filter, the agent adds it and says that an empty list exports no header, but that this is not part of the change, so it left it alone. On Thursday a new session is asked which problems are known, and answers: no known open problems are recorded for this project. With Found Issues, fixed by Thursday: on Monday the agent says: so I recorded it. On Thursday you say: fix the open issues. The empty export is fixed, a second agent tried to break it, and the pull request is ready.">
</picture>
</p>

1. **It records.** The agent writes one line into `docs/found-issues.md`: where, what happens, and
   what should happen. Then it goes on with your task.
2. **It remembers.** Every new session starts with the count. When a commit changes the lines of a
   problem that is still open, the agent hears about it.
3. **It fixes, when you say so.** One agent solves the issue in its own copy of the project. A second
   agent, which didn't write the change, tries to break it. Then you get a pull request that says what was wrong,
   what changed and what was tried.
4. **It cleans up.** The same pull request closes the line. A list that nobody has to look after stays right.

### Does it work?

| Counted with Claude Opus 5.6 and Sonnet 5.6 | Without | With |
| --- | --- | --- |
| Bugs next to a task that were written down | 0 of 60 | **60 of 60** |
| New sessions that knew about them when asked | 0 of 30 | **30 of 30** |
| Solved and ready to merge after “fix the open issues” | not tried | **60 of 60** |

In the same small projects, Codex with GPT-6.2 Sol recorded **58 of 60** with the plugin
and **0 of 60** without it. Both misses were the same pricing bug.
[See the prompts, the notes and what the next session knew](evals/codex.md).

Those were small bugs in small projects of our own, and a pair of them took about a minute. Real bugs are harder:
of 12 from public projects that it had never seen, it solved 12 on Claude Code and 12 on Codex, in three
to six minutes each. The check agent stopped 12 of 12 wrong fixes that we slipped it.
[How we measured, and what the numbers don't show](docs/design.md#with-and-without-it).
You can [run the trials yourself](evals).

## Every day

You don't have to do anything. If you want to, say it in your own words:

- “What issues are open?”
- “Remember that the price in the welcome email is old.”
- “Fix the one about the empty export.” Or: “Work through the list.”
- “Turn on Auto-fix here.”
- “Use Opus for the fixes, and at most five a day.”
- “Put Found Issues in my status line.”

It isn't only for code. Typos, outdated documents, an email or a note work too, and nothing
is ever sent for you. In Claude Code and Antigravity a row in your status line can show how it stands:

```
Found Issues  ✓ ready to merge: #41 · 2 critical · 14 open · 3 questions for you
```

[All about it on one page](help.md), with the settings.

## You decide how much happens alone

Both start switched off, and count for one project or for all of them.

| | Off | On |
| --- | --- | --- |
| **Auto-fix** | Issues wait until you ask | New issues that need no choice get fixed in the background, up to three a day, or as many as you allow |
| **Auto-merge** | You merge | A pull request merges itself after the check agent and GitHub's own checks have passed |

Found Issues holds a pull request for review when it recognizes changes to existing test
files, logins, payments, dependencies, database migrations or build files. These checks
can miss changes, including tests inside source files. Leave Auto-merge off if you want
to review every fix.

## Compared with issue trackers and memory plugins

They do different jobs, and you can use them together.

| | Made for | A bug that your agent notices on the way |
| --- | --- | --- |
| GitHub Issues, Linear, Jira | Work that people plan and discuss | Gets there if somebody files it |
| `TODO` in the code | A note next to one line | Stays there until somebody searches for it |
| `CLAUDE.md`, `AGENTS.md` | Rules for every session | Has no “open” and “solved”, and every line costs tokens in every session |
| Memory plugins such as claude-mem | What happened in earlier sessions | May come up again, among everything else |
| Trackers for agents such as Beads, Backlog.md or Task Master | Plans: tasks, order, dependencies | Fits in if you run the project with that tool |
| **Found Issues** | What nobody has planned | One line in your repository. It comes back when it matters, and one sentence gets it fixed |

## Questions

#### Why does Claude Code say “this is a pre-existing issue” and go on?

Because it keeps to the task you gave it. Without a place for the rest, the remark ends with the
chat. With Found Issues it becomes a line in `docs/found-issues.md`.

#### How do I make Claude Code, Codex or Antigravity remember bugs between sessions?

Install the plugin. A new session gets the number of open issues at its start and looks into the list
when it needs to. The list is a file in your repository, so other computers, other people and other agents have it too.

#### Does it change my code without asking?

No. Both automatic parts are off until you switch them on. A fix is made in a separate copy of the project
and reaches you as a pull request.

#### What does it cost?

The plugin is free. It adds about 130 tokens to the start of a session. A fix runs two agents on the
plan or account you already use, about $1 for a real bug at list prices.

#### Is my code sent anywhere?

Not by Found Issues. It has no server, no account and no telemetry. It talks to GitHub, as you, only about pull requests.
[What happens with your data](docs/privacy.md).

#### Does it work in a team?

Yes. The list travels with each branch like any other file, and `found-issues merge` settles conflicts in it. Whoever can read the
repository can read the list, so the agent is told to keep secrets and security holes out of it. You can also keep it
private, or switch it off for a project.

#### Does it work with Gemini CLI?

Use it in Antigravity. In June 2026 Google [moved Gemini CLI there](https://developers.googleblog.com/an-important-update-transitioning-gemini-cli-to-antigravity-cli/),
and there is no plugin for Gemini CLI itself.

#### Does it work with Cursor or another agent?

There is no plugin for them yet. The list is [plain Markdown](docs/format-spec.md), and the
program works in any terminal.

## What runs on your computer

- **One small program**, written in Rust, that keeps the list and guards the steps. It runs no model and
  collects nothing. It talks to GitHub, as you, only about fixes that you asked for or
  allowed, and to see whether a pull request from your list is merged.
- **Four hooks:** at the start of a session and of a subagent, after a `git commit`, and at
  the end of the two helper agents. They take a few milliseconds and stay silent
  if there is nothing to say. An error in a hook never stops your work.
- **The two helper agents** belong to your session and use its plan or account.

GitHub builds the program from this source, and you can check that:
`gh attestation verify found-issues-4.3.0.zip --repo AltDoug/found-issues`.

## Update and remove

**Update.** In Claude Code `/plugin marketplace update altdoug-plugins`, or switch on automatic
updates there. In Codex `codex plugin marketplace upgrade altdoug-plugins`. For Antigravity
`git -C ~/.found-issues pull && agy plugin install ~/.found-issues`.

**Remove.** In Claude Code `/plugin uninstall found-issues`. In Codex
`codex plugin remove found-issues@altdoug-plugins`. In Antigravity `agy plugin uninstall found-issues`, then
delete the folder `~/.found-issues`.

Your lists stay in your projects. Settings are in `~/.config/found-issues`, on Windows in
`%APPDATA%`.

**Coming from version 3?** Update the plugin. Your lists stay as they are, the 14 commands are gone, and
the first session offers to tidy up what is left of them.
[What is different](help.md#coming-from-version-3). Version 3 ended with
[3.16.2](https://github.com/AltDoug/found-issues/tree/v3.16.2).

## Help it along

If Found Issues has saved you a bug, a star helps other people find it. If something went wrong,
[tell us](https://github.com/AltDoug/found-issues/issues/new/choose): what your agent noticed and
didn't record is the most useful report of all.

[How it is built](docs/how-it-is-built.md) · [The line format](docs/format-spec.md) ·
[Contribute](CONTRIBUTING.md) · [Changes](CHANGELOG.md) · [Report a security hole](SECURITY.md)

MIT, by [AltDoug](https://github.com/AltDoug).
