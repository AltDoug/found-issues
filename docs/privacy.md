# Privacy

Found Issues collects no personal data. There is no account, no server of ours, no
statistics and no advertising. This page says what happens with the data in your projects. It holds
from version 4.2.2 on. Last changed on 25 December 2026.

| What | Where it is | How long |
| --- | --- | --- |
| The list of issues: a date, a place and a description of each problem | `docs/found-issues.md` in your project, or a private list in its Git folder. Without Git `.found-issues.md` | Until you delete it |
| Your settings | `~/.config/found-issues`, on Windows `%APPDATA%`, and the Git folder of the project | Until you delete them |
| Copies of the project during a fix | `.claude/worktrees` in the project | Until the fix is done or given up |
| What became of the pull requests that the list names | The Git folder of the project. Without Git beside your settings | Until you delete it. What is older than 30 days goes with the next change |
| Your newest 200 answers to questions about an issue | The Git folder of the project | Until you delete that folder |
| What the two agents said about a fix, and a safety copy of the newest 200 issues | The Git folder of the project | Until they are merged or no longer needed, at the latest when you delete that folder |

**Who gets it.** We get none of it. The program contacts only the Git server of your project and GitHub,
through your own `git` and `gh` and with your own login:

- When you ask for a fix, or have switched on Auto-fix, it fetches the project, pushes a branch and opens
  a pull request. The branch holds the changed files and the list as they are. The pull request also says
  what the problem was, what the fix does and what the check found.
- It asks GitHub what became of its pull requests and of those on GitHub that the list names, for example
  for the status line.

**What it leaves out.** The text of a pull request has `~` instead of your home folder, because its name is
often yours, and leaves out every line that looks like it holds a key. Such a text doesn't get into the list
either. Apart from that the list holds what the agent wrote, also a path on your computer, and no program
recognizes every key. So look at the list before you publish a project.

A list in `docs/found-issues.md` is part of your project. Whoever can read the project can read
it. If you don't want that, say “keep the list private”.

**The agent you work with** (Claude Code, Codex, ChatGPT, Antigravity) reads the list and your files, and
its maker's rules apply to that: [Anthropic](https://www.anthropic.com/legal/privacy),
[OpenAI](https://openai.com/policies/privacy-policy/), [Google](https://policies.google.com/privacy).

**Your choices.** Say “switch Found Issues off here”, or delete the list and the settings at any time.
Removing the plugin leaves the list in your project, because it is yours.

**Questions?** [Open an issue](https://github.com/AltDoug/found-issues/issues), or write a
[private message](https://github.com/AltDoug/found-issues/security/advisories/new) if others should not read it.
