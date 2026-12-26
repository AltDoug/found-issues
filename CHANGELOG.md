# Changes

What changed for people who use Found Issues, newest first.

## [4.3.0] - 2026-12-26

**Found Issues now fixes in Google Antigravity too.** Until now it only kept the list there.

### New
- **“Fix them” works in Antigravity:** one agent solves the issue, a second one tries to break the
  fix, and you get a pull request. Gemini Neon fixes and Gemini Helium checks, or a model of your choice.
- Auto-fix and Auto-merge work there as well. If you have switched one on for Claude Code, it is on in
  Antigravity too.
- A commit that changes the lines of an open issue gets the same reminder there as in Claude Code
  and Codex.

### Fixed
- **Auto-merge merges fixes with tests again.** The fix agent added its tests to files that exist
  already, and since 4.2.2 such a change waits for you. With Auto-merge on it puts them into a new file now.
- With Auto-merge on, a change to the settings of more test programs waits for you, such as `phpunit.xml`.
- In Antigravity on Windows the start text of a session didn't arrive.
- If the program may not write to the Git folder, for example in a sandbox, it says so.
- README and help now say that in Codex you merge yourself, also with Auto-merge on. Codex doesn't
  show the program which agent gave the verdict.

## [4.2.2] - 2026-12-25

Smaller holes that a review of the whole program found. Most of them need somebody who can
already write to your list or your project.

### Fixed
- With Auto-merge on, a change waits for you as soon as it touches an existing test, also if it only
  adds a line there. So does a new `__init__.py` among the tests.
- **Only your own answer counts as yours.** An answer that somebody else wrote into the list is
  told to the agents as a part of the report. Auto-fix leaves such an issue alone until you
  have answered it with `answer`. An answer from before this version counts as one of those.
- A pull request calls nobody and closes no issue any more because of a text that only looks like code.
- An issue with a private list closes when the fix has really arrived. That a commit names the
  pull request is no longer enough.
- If a pull request exists already, only one from the project itself is taken for yours.
- The start text of a session names a waiting issue only by its ID.
- Signs that nobody can see are refused by `log`, which names the sign, and shown as � elsewhere.
  Those that Persian and Indian words and joined emoji need stay.
- Links that belong to a project no longer lead a list or the copy for a fix out of it, and `fix
  start` reads only usual files of the project.
- A list with very many conflict markers no longer takes long to read.
- The help said that a downloaded project can never change your settings. That is true for one that
  you clone or unpack, but not for a folder that comes with its `.git`. It says so now.

## [4.2.1] - 2026-12-25

An update for everybody who lets Found Issues fix things, above all with Auto-merge on.

### Fixed
- **Only a pass is a pass.** If the check agent could not check a change or gives no clear answer,
  the change waits until there is one.
- **A pull request holds what was checked.** The fix is one commit now, made of what the check
  agent saw. Until now every step of the fix agent went out, also what was gone again at the end.
- With Auto-merge on, more always waits for you: more build files and services that test or
  publish, the settings of agents and editors, and a fix with newer work of others in it.
- The program writes a new list only to a file that it made itself.
- After a commit, the look at your list starts no program that is named in the settings of a folder.
- `log` no longer lets a text through that reads like an answer you gave.

## [4.2.0] - 2026-12-24

### New
- **An edition for the plugin directory of ChatGPT and Codex.** That directory takes no
  hooks, so this one has skills only, and a setup that adds one paragraph to your `AGENTS.md` if you
  agree. Each release holds it as `found-issues-directory-VERSION.zip`. It isn't listed there yet. If
  you have installed Found Issues with the two commands, you have the fuller edition: keep it.
- A page about [what happens with your data](docs/privacy.md).

### Fixed
- The part “The fix” of a pull request was empty if the program didn't hear the fix
  agent itself, for example in Antigravity. Now it says what the commits say.
- The name of a branch, the place in a pull request and the reason why an entry is closed could hold the
  path of your home folder. A reason or an answer that looks like a key no longer gets into the list.
- If a fix solves several issues, a verdict that mentioned the folder of the copy could count for the
  wrong one.
- A list that names a pull request on another server no longer makes `gh` ask that server.
- A fix that changes only tests had “Close … in the list of issues” as the title of its pull request.

## [4.1.1] - 2026-12-24

### New
- The installed plugin says how to report a security hole (`SECURITY.md`), and Codex finds
  its icon also where it asks for a small one.

## [4.1.0] - 2026-12-24

### New
- **A row for your status line.** It says what is critical, what is open and how many
  questions wait for you. It follows a running fix, and tells you when a pull request is ready
  to merge or its checks have failed. Click on a number to open the list, or on a pull
  request to open it. Say “put Found Issues in my status line”.

### Fixed
- Issues whose pull request is merged no longer count as open, and close with the next
  change of the list. Until now some stayed “in PR” for ever, above all in a list outside
  Git, which “tidy up after version 3” skipped.
- The counter of version 3 uses words instead of a question mark.
- “Fix the list” solves issues in the same file together. One pull request for each of them
  led to a conflict as soon as you merged the first.

## [4.0.1] - 2026-12-23

### Fixed
- A finished fix waits for you if Auto-merge is off, also if your own rules let the agent
  merge its work. If a step of a fix is refused, the agent stops and tells you, and
  doesn't publish the change in another way.

## [4.0.0] - 2026-12-23

Written anew as one small program with two helper agents.

### New
- **A fix agent and a check agent.** Say “fix the one about …” and get a pull request. The
  check agent didn't write the change and tries to break it. It works for bugs, tests, typos,
  outdated documents, and for an email or a note that you paste.
- **Two switches, both off at first.** Auto-fix solves new issues in the background, one
  after the other. Auto-merge merges a pull request after the check agent and GitHub's
  checks have passed.
- **You choose the models** for fixes and checks, or leave it on auto.
- **Windows, Mac and Linux** without Bash, `jq` or anything else to install besides Git.
- **Private lists, or none.** Per project or everywhere.
- **Antigravity** can record and show issues.

### Different
- The branch that fixes a problem closes it in the list too. Nothing has to be synced or
  linked to a pull request any more, and two branches that change the list merge entry by entry.
- Two skills replace the 14 commands. Plain words are enough.
- Hooks start only when they have a job. Version 3 started two for every shell command.
- A new session gets a few lines and not a page.

### Gone
- The old Auto-fix with its sweeps and queues, and the commands `annotate-pr`,
  `annotate-commit`, `sync`, `promote`, `archive`, `doctor` and `setup`. The program says what
  to do instead.
- Automatic changes to your status line. A counter that is there keeps working.

### Coming from version 3
- Your lists stay as they are. Say “tidy up after version 3” once.
- Auto-fix and Auto-merge start off, also if you had the old Auto-fix on.
- Codex asks you to approve the plugin's hooks, and again after each update.

[4.0.1]: https://github.com/AltDoug/found-issues/compare/v4.0.0...v4.0.1
[4.0.0]: https://github.com/AltDoug/found-issues/compare/v3.16.2...v4.0.0

## Up to version 3.16.2

See the [changes of version 3 and older](https://github.com/AltDoug/found-issues/blob/v3.16.2/CHANGELOG.md).
