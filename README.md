<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-lockup-dark.png">
    <img src="assets/brand/logo-lockup-light.png" alt="found-issues" width="300">
  </picture>
</h1>

> Your agent notices a problem, says “not related to this change”, and forgets it.
> **Found Issues** writes it down, brings it back when it matters, and can have it fixed.

[![tests](https://github.com/AltDoug/found-issues/actions/workflows/test.yml/badge.svg)](https://github.com/AltDoug/found-issues/actions/workflows/test.yml)
[![license: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

A plugin for **Claude Code**, **Codex** and **Antigravity** on Mac, Windows and Linux.
You need Git, and for pull requests the [GitHub command line](https://cli.github.com).

## What it does

<p>
<picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="assets/readme/story-dark-narrow.png">
  <source media="(max-width: 600px)" srcset="assets/readme/story-light-narrow.png">
  <source media="(prefers-color-scheme: dark)" srcset="assets/readme/story-dark.png">
  <img src="assets/readme/story-light.png" alt="You ask for a date filter. The agent adds it and says: on the way I saw that an empty list exports no header. That's not part of this, so I recorded it. Later you say: fix the one about the empty export. A fix agent solves it, a check agent tries to break it and can't, and a pull request is ready for you to merge. In docs/found-issues.md the line changes from open to fixed.">
</picture>
</p>

What your agent notices on the way becomes one line in `docs/found-issues.md`, a file in
your project. Every later session knows about it, on every computer that has the project.

When you want it solved, one helper agent fixes it. A second one, which didn't write the
change, tries to break it. Then you get a pull request that says what was wrong, what
changed and what was tried. The same change closes the line in the list. In our last trial
this solved 12 of 12 bugs from public projects that it had never seen, on Claude Code and
on Codex. [How we measured](docs/design.md#before-400-goes-out)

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

**Antigravity.** It records and shows issues. It doesn't fix them yet.

```bash
git clone --depth 1 --branch plugin https://github.com/AltDoug/found-issues.git ~/.found-issues
agy plugin install ~/.found-issues
```

There is nothing to set up. Let your agent install it if you like: [AGENTS.md](AGENTS.md).

## Every day

You don't have to do anything. If you want to, say it in your own words:

- “What issues are open?”
- “Remember that the price in the welcome email is old.”
- “Fix the one about the empty export.” Or: “Work through the list.”
- “Turn on Auto-fix here.”

It isn't only for code. Typos, outdated documents, an email or a note work too, and nothing
is ever sent for you. [All about it on one page](help.md), with the settings.

## You decide how much happens alone

Both start switched off, and count for one project or for all of them.

| | Off | On |
| --- | --- | --- |
| **Auto-fix** | Issues wait until you ask | New issues that need no choice get fixed in the background, up to three a day, or as many as you allow |
| **Auto-merge** | You merge | A pull request merges itself after the check agent and GitHub's own checks have passed |

Even then, changes to existing tests, logins, payments, dependencies, database migrations
and build files always wait for you.

## What runs on your computer

- **One small program** that keeps the list and guards the steps. It runs no model and
  collects nothing. Only a fix that you asked for or allowed talks to GitHub, as you.
- **Four hooks:** at the start of a session and of a subagent, after a `git commit`, and at
  the end of the two helper agents. They take a few milliseconds and stay silent
  if there is nothing to say. An error in a hook never stops your work.
- **The two helper agents** belong to your session and use its plan or account.

GitHub builds the program from this source, and you can check that:
`gh attestation verify found-issues-4.0.0.zip --repo AltDoug/found-issues`.

**Your list travels with your project.** Whoever can read the project can read it, so your
agent is told to keep secrets and security holes out of it. You can also keep a list private,
or switch it off for a project.

## Coming from version 3

Update the plugin. Your lists stay as they are. The first session says what is new and
offers to tidy up. [What is different](help.md#coming-from-version-3).

<details>
<summary>Going back to version 3</summary>

Version 3 can read the lists that version 4 wrote. It stays where it is and gets no
more changes.

```bash
claude plugin uninstall found-issues@altdoug-plugins
claude plugin marketplace add AltDoug/claude-plugins@v3
claude plugin install found-issues@found-issues-3
```

```bash
codex plugin remove found-issues@altdoug-plugins
codex plugin marketplace add AltDoug/claude-plugins --ref v3
codex plugin add found-issues@found-issues-3
```

Its [documents](https://github.com/AltDoug/found-issues/tree/v3.16.2) are at its last version.

</details>

## Update and remove

| | Claude Code | Codex |
| --- | --- | --- |
| Update | `/plugin marketplace update altdoug-plugins`, or switch on automatic updates there | `codex plugin marketplace upgrade altdoug-plugins` |
| Remove | `/plugin uninstall found-issues` | `codex plugin remove found-issues@altdoug-plugins` |

Your lists stay in your projects. Settings are in `~/.config/found-issues`, on Windows in
`%APPDATA%`.

## More

[How it is built](docs/how-it-is-built.md) · [The line format](docs/format-spec.md) ·
[Contribute](CONTRIBUTING.md) · [Changes](CHANGELOG.md) · [Report a security hole](SECURITY.md)

MIT, by [AltDoug](https://github.com/AltDoug).
