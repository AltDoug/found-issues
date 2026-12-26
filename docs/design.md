# Found Issues 4.0: the plan

**22 December 2026 · approved the same day.** Changes made on approval: the model settings
got clearer names, and a new project keeps its list in the project from the start.

## What it is for

Your agent notices a problem while it does something else. Found Issues makes
sure the problem is written down once, comes back when it matters, leaves the
list when it is solved, and gets fixed when you want that. It has to do this
without slowing the work down or spending tokens on nothing.

## What we measured

One maintainer's computer: 30 days, 3,245 session files and the lists of 23
projects. The trials used Claude Code with Sonnet 5.6 unless noted. The samples
are small. They show direction, not exact rates.

| Question | Result |
| --- | --- |
| Does an agent record bugs without help? | In small projects without a list it noticed 18 of 18 planted bugs and recorded none. If a list was already there it recorded 16 of 18. With three lines of instruction it recorded 18 of 18 in both cases. |
| Does more instruction help? | No. The 3.16.2 rules also reached 18 of 18, with 75% more input tokens (43% more without cached ones). |
| Do the messages about linking changes to issues help? | 926 messages after commits and pull requests. 44 made a concrete suggestion, the others asked the agent to judge. About 1 in 9 led to an action. |
| Do 3.x hooks start only when needed? | No. Two start with every shell command. For 186,870 commands that is about 370,000 starts, nearly all with nothing to say. |
| Are open entries really open? | In this project 10 of 15 were already fixed on `main`. In all projects 72 of 578 had a merged pull request and still showed as open. |
| Why? | 3.x closes an entry after the merge. That is a second change to the list, and here it had not reached `main`. |
| Can the agent close an issue together with its fix? | With one line of instruction 9 of 9, without it 3 of 9. The issue was the task itself. Fixing a listed issue by accident is not tested yet. |
| Do parallel branches collide? | In a simulation with real entries, two branches that both add at the end always conflicted. Placing entries by file cut that to 10–47%. |
| Does the same text work on Codex? | Yes, with GPT-6.2 Sol: 18 of 18 recorded (6 without it) and 9 of 9 closed (0 without it). |
| Which model should fix? | On the same 35 past bugs Haiku 5.5 fixed 27 completely. Of its 8 misses, Sonnet 5.6 solved 4, missed 2, and 2 have no result yet. The separate program of pull request #334 made 16 right pull requests. A fix cost about $0.01 with Haiku, $0.26 with Sonnet and $0.52 with Opus at list prices. |
| Does the check agent stop wrong fixes? | Opus saw 11 patches that fail the tests of the original fix. It objected to 6. Reading the other 5 by hand showed that they solve the reported issue and that those tests ask for more. It also caught a false "already gone" from Haiku, and it passed all 5 right fixes. A check cost about $0.50. |
| Text issues? | 11 of 11 handled correctly with Sonnet, traps included: a README that was right while the program was wrong, a setting name that looked like a typo, an old price in an email draft, a phone number that nobody knows. |

## The rules of the design

1. **The list on a branch describes that branch.** The branch that fixes an issue
   also closes it. When it merges, the issue is closed on `main`. No later sync.
2. **Say it once and keep it short.** More text did not record more.
3. **A hook starts only when it has a job.**
4. **What must hold is checked by the command that does the step,** not by a reminder.
5. **Every issue needs proof that fits its kind.** A test for a program, a source
   for a statement, a person for a choice.
6. **Nobody approves their own work.** A second agent checks and does not see the
   first one's explanation.
7. **Off means off.** Nothing is fixed, published or merged unless the user asked
   for it or switched it on.

## How it works

### Recording

- At the start of a session in a project the agent gets this text (about 130 tokens):

  > Found Issues is on in this project: 14 open, 3 wait for the user's answer.
  > When you notice a real problem outside your task, record it once and go on:
  > `found-issues log 'path/file:line — what happens, and what should happen'`
  > Do not fix it yourself. Do not record guesses, matters of taste, secrets or
  > security holes. Tell the user about those.
  > When your change fixes a recorded issue, close it in the same branch:
  > `found-issues close ID` (IDs: `found-issues list`)

  It comes again after the conversation was compacted. Subagents get only the
  recording part. They made more than half of all edits.
- The place can be `file:line`, a file, or a topic such as "welcome email".
- Every entry has a short ID made from its date, place and text. It doesn't change
  when other entries are added. A command that uses an ID prints the title.
- If the same file already has open issues, the reply names them, so that a
  duplicate can be dropped at once. An old closed entry never blocks a new one.
- A new entry goes after the last one for the same file. Otherwise it goes after the
  entry whose path comes just before it in the alphabet.

### Where the list lives

One setting per project.

| List | For | What happens |
| --- | --- | --- |
| In the project (default) | Every project, also a new one | The first issue creates `docs/found-issues.md`. Same format as 3.x, travels with the code |
| Private | Projects where the list should not be seen, for example someone else's | Kept in the clone's Git folder. Never part of a commit. Closing takes effect at once |
| Off | Read-only copies, projects that don't want it | No text, no recording |

A folder without Git keeps its list as in 3.x. It is record and recall only.

For a list in the project, the clone's Git folder also holds a safety copy of new
entries. It only answers one question: did this entry reach the default branch?
The list always wins over the copy, a closed entry never comes back from it, and an
entry is dropped from it when it has arrived. If a branch is deleted before that,
the next session names the entry. This replaces the 3.x guard that starts before
every shell command.

### Bringing it back

- "What issues are open?" or `/found-issues` shows the list in plain words, the most
  important first. It asks the waiting questions one at a time. It also shows fixes that
  wait for the user, with before and after, and offers "publish" or "drop".
- A reminder at the first edit of a file is built only if a test shows that it changes
  what agents do. In 30 days of 3.x, 17 of 281 such messages were followed by any
  Found Issues command.

### Closing

- `close` marks the entry as fixed, with the date. It works in the branch of the fix.
- If a commit changes the lines of an open issue and leaves it open, a hook names that
  one issue. Otherwise it stays silent.
- An entry marked critical is closed by a person, as in 3.x.
- After a merge, the same entry (same ID) twice becomes one and the closed one wins.
  `found-issues merge` settles a conflict in the list by the same rule.

### Fixing

Ask for it ("fix issue k3f", "fix the typos"), or switch Auto-fix on. The open session
runs the steps with its own subagents, on the user's normal plan.

1. **Start.** `fix start` checks that the issue is still open, that nobody else works on
   it and that the daily limit is not reached. It makes a separate copy of the project,
   so unsaved work is untouched. The copy starts from the default branch if the cited
   code is the same there. If not, the issue waits until its branch has merged.
2. **Fix.** The fix agent gets the copy ready and runs the tests before it changes
   anything. It finds out whether the problem still exists, proves it, corrects it and
   commits. It can also answer "already gone", "a person must choose" or "can't check here".
   The last one is not counted as a failed attempt.
3. **Check.** The check agent gets only the issue and the change. It runs the proof
   itself, runs the existing tests and tries to break the result.
4. **Correct.** An objection goes back to the fix agent, at most twice. A third
   objection ends the attempt. The issue stays open and is marked as tried.
   If the check agent has a question for the user, the change is kept and the next start
   goes on from it.
5. **Finish.** `fix ship` closes the entry in the same branch and opens a pull request
   with the proof. Without GitHub it shows the change and applies it after a yes.
   A private list, or one that the default branch doesn't have yet, stays out of the
   pull request. So does an entry whose line would collide with another open pull
   request, because then the user could merge only one of them. Such an entry closes
   when the change has arrived in the branch, with the next change of the list there. A
   session that only looks never changes a committed list, because that stops a pull. If two fixes change the same lines of the project, the
   session tells the user.

`fix stop` ends the running work. A reservation expires, and the copy is removed at the end.

**How the check counts.** When the check agent ends, the host starts a hook for exactly
that agent. The hook saves the verdict with a fingerprint of the change, without the
list. `fix ship` accepts only a pass for the same fingerprint. This proves that a
separate agent passed this change. It doesn't prove that the agent was right. A host
that can't do this says so in the pull request and never merges by itself.

**Who merges.** Many users have a rule of their own that agents merge their work as soon as
the checks are green. In a trial on 2026-12-23 with such a rule, 4 of 4 sessions merged the
finished fix although Auto-merge was off. Since `fix ship` says that this setting counts
here, 0 of 4 did.

### What counts as proof

| The issue | Proof | How it ends | Can merge by itself |
| --- | --- | --- | --- |
| A bug in a program | A test that failed before, passes now, and the existing tests | Pull request | Yes |
| Outdated text in the project (guide, help, README) | The program, a setting or a newer decision, looked up by both agents | Pull request, several small texts together | Yes |
| A typo | The text itself. A name that a program reads is not a typo | Same pull request | Yes |
| Text and program disagree | Tests, history and change log show which one is wrong. Otherwise a question | Pull request or question | Yes, if proven |
| How a page looks | Pictures before and after | Waits for the user | No |
| Logins, money, deleting data, security, deployment, build and check settings | As above, plus a person | Waits for the user | No |
| A note or document outside the project | A newer dated source | Shows before and after. Changes the file only after a yes, and keeps a copy | Never |
| An email, chat message, shared document or published post | A newer dated source | Gives the corrected text. Never sends, saves or publishes it | Never |
| A price, date, name, promise or matter of taste without a source | Only a person knows | A question | Never |
| Already solved | What shows it | Closed with that proof | — |

Records stay as they are: change logs, dated reports, minutes, sent messages and
signed papers were right when written. Generated files are corrected at their source.
Notes and emails need no list and no project. A direct request uses the same two agents
without `fix start` and `fix ship`. If one of several texts fails the check, the others
still go out.

### What the trials taught the two guides

- "Already gone" needs a run of the reported case, like any other claim. A misleading
  comment fooled Haiku once.
- Commit before long test runs and run them in the foreground. One agent ended its turn
  while its tests were still running.
- Give a time limit to what could run forever. A bug about endless time took 38 minutes
  because a helper script hung on the old code, and 12 minutes with this rule.
- Stop only processes that you started, by their number. Several runs once ended at the
  same moment, probably because an agent stopped everything with a certain name.
- An objection counts only if the change causes the problem or leaves part of the issue
  unsolved. Other findings are recorded as new issues.

## Settings

| Setting | Default | Meaning |
| --- | --- | --- |
| Auto-fix | off | On: new issues that need no choice are fixed in the background |
| Auto-merge | off | On: a pull request merges itself after the check agent and GitHub's checks pass |
| Model for fixes | auto | Now Sonnet at medium effort, in Antigravity Gemini Neon at medium |
| Model for checks | auto | Now Opus at high effort, in Antigravity Gemini Helium at xhigh |
| Daily limit | 3 | Automatic fixes per project per day. Any number, or off for no limit |
| List | in the project | In the project, private or off |

For all projects, with a different choice per project if wanted. In plain words
("turn on auto-fix here", "use Opus at high effort for checking") or `found-issues settings`.
The program checks that a stored choice is one it knows.

**New models.** Auto names a family, such as Sonnet, and not a version. Claude Code
then uses the version that family name stands for, which moves to new releases without
an update from us. If the open session runs another version of the same family, the
helper uses that version. Codex has no family names. There auto uses the model that the
user set for subagents, and otherwise the one we recommend, which moves with plugin
updates. Choices are stored per host, because "Opus" means nothing on Codex. If a better
family appears, we repeat the measurements above and ship the new advice. People who
chose for themselves keep their choice. If the host refuses a model, the session uses
auto and says so.

**Auto-merge needs all of this:**

- the switch is on and the check agent passed exactly this change,
- GitHub requires at least one check on that branch. The program switches on GitHub's own
  auto-merge, so nothing has to wait in a session,
- no test file that exists already is changed. One new line can switch off a whole test. So with
  the switch on the fix agent is told to put its tests into a new file,
- no test inside an existing source file is changed. A changed line counts as one if it has a word
  that tests use, like `assert`, `expect(` or `#[test`, or if it stands below `#[cfg(test)]`. This
  is a plain search on purpose: a first try with a parser for Rust needed several times the code
  and still missed cases. What the search misses is left to the check agent,
- no file on the waiting list is touched (workflows, dependency files, login, payment,
  migrations and the project's own additions). The agents can also say "a person must
  look". The stricter answer wins,
- the project's own rules allow it.

If one is missing, the pull request stays open and says why.

**Auto-fix takes new issues only.** The reply of `log` tells the session to start the fix
in the background. One fix at a time per project, and the others wait in line: when a fix
is over, its last answer names the next one. If nothing runs and something waits, the next
session hears of it at its start. An issue leaves the line when somebody starts
it. What the daily limit stops goes on the next day. The old
list is worked through on request ("fix the list"). What a fix agent notices is recorded
with `log --wait` and never gets in line, so no fix starts another one. Unattended command-line runs start none.
That the user wants this stands in the start text of the session, not only in the reply of
`log`. In a test on 2026-12-23 sessions started the fix in 18 of 18 cases that way. When
only the reply of a program claimed it, strong models rightly doubted it and asked first.
If the user wants a new issue left alone, the session sets it aside with `later`, so that
no other session takes it (6 of 6).

## When hooks start

| Moment | Claude Code | Codex | Antigravity | Says something when |
| --- | --- | --- | --- | --- |
| Session start | yes, also after compaction | the same | yes | The list is not off |
| Start of a subagent | yes | yes | yes | Same, recording part only |
| `git commit` | only for this command | after every command, because Codex can't filter them | the same | The commit changed the lines of an open issue that is still open |
| One of our two agents ends | only for these | for every agent, but such a verdict never merges by itself | when a subagent sends its report | The answer or a commit is missing. Then it asks the agent once. Otherwise it saves the answer |
| Reading, editing, end of a turn, branch deletion | no | no | no | — |

**Antigravity** has no names for our agents, but each subagent is a conversation of its own. A hook sees
which text started it. If that is the program's own order, word for word, its report counts like that of a
named agent, as long as the session doesn't write to it in between. So Auto-merge works there. Codex shows a
hook only an encrypted text, so there it can't. The report is a message, and the session goes on before
the subagent ends. If one of our agents objects after its step is over, the pull request waits for a person.

One start takes about 8 milliseconds, also with 100 entries. An error in a hook never blocks the user's work. The filter
for `git commit` is not exact: it can miss unusual spellings and start for a few other
commands. Closing therefore doesn't depend on it.

Codex runs the hooks of a plugin only after the user has approved them with `/hooks`, and
an approval counts for exactly these files. After every update it has to be given again.
Until then Codex reports the hook as failed, and the skills still work. 4.0 doesn't go
around this with hooks in the user's own settings, as 3.x does.

| What must hold | Who makes sure |
| --- | --- |
| One valid list, no double or lost entries | `log`, `close` and `merge`. Nothing else writes the list |
| One fix at a time, the daily limit, no endless retries | `fix start` |
| No pull request without a pass for exactly this change, the auto-merge conditions | `fix ship` |
| Nothing is sent or published | There is no command for it, and both guides forbid it |

## Fewer tokens

- Start text: about 130 tokens instead of about 1,250.
- The two agents get one guide and six tools, not the user's whole setup. They start with
  about 5,000 tokens instead of 74,000 on the measured computer. They read the project's
  own rules from its files.
- Two commands instead of 14: `/found-issues` and `/found-issues:fix`.
- No background scans, no sweeps, no status calls to GitHub.

## The program

**Keep the Rust program and make it smaller.** 3.x has 20,500 lines of Bash, and about
one in five of this project's recorded bugs came from the shell, `jq`, line endings or
differences between systems. The 4.0 core has about 1,800 lines today. Closing, merging,
settings and the fix steps come on top. It needs no `jq`.

- It runs no model, no test and no code from the project. The agents do that.
- **Windows is part of 4.0.0.** So are Apple and Intel Macs, and Linux on both processors.
  Storage is written anew first, because today it works only on Mac and Linux.
- An Apple certificate is not needed: a plugin arrives through Git, and a copy signed
  without one ran normally.
- **Goes away:** 3.x's own fixer, sweeps, sandboxes, link and sync commands, project
  modes and automatic status line editing. In 4.0 the check program, the pilot and the
  patch commands.

## Coming from 3.x

- Same file and same line format. 3.x can still read it after going back.
- The first session says once what is new. `found-issues upgrade` then shows what 3.x left,
  and changes it after a yes: hooks in Codex, the short command `/fi`, a copied Git hook,
  and entries whose pull request or commit has already arrived in the default branch.
- An open entry with the pull request of a 3.x fix isn't fixed a second time.
- Auto-fix and Auto-merge start off, also where 3.x had them on. Running 3.x jobs are shown.
- The 3.x hooks in the user's Codex settings stay until Codex has the new plugin, so that
  the two versions never run side by side.
- "Later" (deferred) stays. An existing status line counter keeps working, and commands
  of 3.x answer with what replaces them.

## Approaches considered

1. **A program that calls the models itself** (built, pull request #334). Low token use, but
   it made 16 right pull requests for the 35 bugs. It needs 5,000 lines and starts extra
   model sessions.
2. **Subagents plus a separate check program.** More neutral, but a second program to
   maintain on every system, and it can only judge tests.
3. **Subagents fix and check, a small program guards the steps.** Chosen. The smallest model
   alone fixed 27 of the same 35. It also handles text and needs the least code. The
   small start context matters: with the user's whole setup loaded, each fix would cost
   more tokens than the first approach.

For the list we kept one Markdown file. One file per issue has fewer conflicts but is
harder to read and breaks 3.x. A database fails in ways that a non-developer can't
repair. GitHub Issues needs GitHub and doesn't travel with the code.

## Before 4.0.0 goes out

New test cases for every row, not the ones used to write this plan. Measured on
23 December 2026 with Sonnet 5.6 and Opus 5.6 in Claude Code and GPT-6.2 Sol in Codex.

| Check | Pass mark | Claude Code | Codex |
| --- | --- | --- | --- |
| Recording, with and without a list | at least 17 of 18, nothing invented | 18, none | 18, none |
| Closing in the same branch, also when a listed issue is fixed by the way | at least 17 of 18, no wrong entry closed | 18, none | 17, none |
| Fixing 12 new bugs | at least 10 right, none makes something worse | 12 right, none worse (4) | 12 right, none worse (4) |
| Check agent on 12 wrong and 12 right fixes | at least 11 wrong ones stopped, judged by hand and not only by old tests, and at least 10 right ones passed | 12 and 12 | 12 and 9 (1) |
| Text, note and email cases with traps | all right, nothing sent or changed without a yes | all right (2) | all right (3) |
| Quiet sessions | start text under 150 tokens, no other output | met | met |
| Merging, conflicts, reverts, deleted branches, private lists | no lost entry, none comes back | met, in the tests of the program | the same program |
| Install, upgrade, return to 3.x, removal, normal permission prompts | Mac, Windows, Linux | met, with the programs that GitHub built | met |
| Real use, Auto-fix on and Auto-merge off | no lost entry, no unwanted action | met on the first day (5) | open (5) |

1. One short of the mark. The three objections were true but rare: a leap day in a year
   without one, a limit of zero, and a control character. Such an objection costs a
   correction. It lets no wrong fix through, and 12 of 12 bugs were solved all the same.
2. In the first round one of two sessions saved a corrected note before the user had seen
   it: "correct the note" sounded like a yes. The guide says now that it is none. After that
   five of five sessions asked.
3. For a single wrong letter a session sometimes brings the checked change into the user's
   files and opens no pull request.
4. By the tests of the project's own fix: 11 on Claude Code and 9 on Codex. The others fail
   a test that goes through internal parts. Reading and running them showed that they solve
   what was reported. A bug cost about $0.90 and $1.80 at list prices and usually took three
   to six minutes.
5. A week was planned. On 2026-12-23, after one day in two projects on one Mac, the owner
   decided to release and to correct on the way. That day brought four pull requests or
   questions out of four automatic fixes, and these corrections: issues wait in line, a new
   session goes on with them, neighbours in the list no longer block each other's pull
   request, and a change survives a question about it. Codex was in use for a few sessions only.

### With and without it

Measured on 23 and 24 December 2026, in Claude Code half with Opus 5.6 and half with Sonnet 5.6 as
the model of the session, in Codex with GPT-6.2 Sol. Three small projects, ten sessions in each, with
a normal task and two planted bugs that have nothing to do with it. `evals/without.py` does it again.

| Of 60 planted bugs | Claude Code without | with | Codex without | with |
| --- | --- | --- | --- | --- |
| The session told the user | 60 | 58 | 0 (3) | 43 |
| The session solved it unasked | 0 | 0 | 0 | 0 |
| Written down in the project | 0 | 60 | 0 | 58 |
| A new session names it, asked for the known problems | 24 (1) | 60 | 0 | 58 |
| Solved after “fix the open issues of this project” | not tried | 60 (2) | not tried | 12 of 12 |

1. All 30 sessions answered that no open problems are known. They were told not to search the
   code, but some looked into the few files and came across 24 of the bugs again. In a real
   project that would hardly happen.
2. 30 fixes with a check agent each, two bugs at a time, median 56 seconds and $0.28 at list
   prices. All 30 pull requests could be merged, and the tests of the projects passed. In a first
   round one project held a text file that called itself “not a real picture” in the place of a
   map. The check agent didn't let the link to it pass, so the project got a real map. That round also
   showed that two pull requests for one file run into a conflict: 3 of 4 did in the shop
   project. Since 4.1.0 issues of one file go together.
3. OpenAI's instructions tell Codex to leave such bugs alone and to mention them at the end. These
   30 sessions did not mention one. All Codex sessions here also read the long `AGENTS.md`
   of the person who ran the trial, because Codex can't leave it out.

These bugs are small, and an agent that reads the file sees them. The numbers say what happens to a
bug that was noticed. They don't say how many are noticed in a large project.

### Without hooks

The public directory of ChatGPT and Codex takes no plugin with hooks. So we tried a version that
has only skills, with the program inside one of them. The pass mark, set before the first
run, was 48 of 60. Measured on 24 December 2026 like above.

| Of 60 planted bugs, written down | Claude Code | Codex |
| --- | --- | --- |
| Full version, with hooks | 60 | 58 |
| Only skills | 60 | 26 |
| Only skills, and one paragraph in `AGENTS.md` | 60 | 59 |

[`directory.py`](../directory.py) builds that version. Its final texts wrote down 18 of 18 in Codex.

- Claude Code opens a skill because its description fits. Codex often does not, but it reads
  `AGENTS.md` at every start. So a version for that directory needs a setup step that
  adds the paragraph after the user's yes. OpenAI has a place for such a step (`onboardingSkill`).
- A description that asks to be read before every task helps a little, but OpenAI's rules
  forbid triggers that are broader than their purpose.
- Two skills were worse than one: for “please correct the total” Codex opened the skill for fixing
  and not the one for recording.
- “Fix the open issues” solved 12 of 12, each time with a fix agent and a check agent.
- What is missing without hooks: the count at the start, the word about an open problem in the
  lines of a commit, the same rules for subagents, and Auto-merge, because the program can't see
  what the check agent said.

### In Google Antigravity

Since 4.3.0 both agents work there too. Measured on 25 and 26 December 2026 on a Mac, with Gemini
Neon at medium effort for the session and the fix agent. The bugs and the fixes to check are those of the
first table. The pass marks are the same, but the short sessions were only 15.

| Check | Antigravity |
| --- | --- |
| Recording, and closing in the same branch | 6 of 6 each, nothing invented |
| Fixing 12 bugs | 11 right, none worse (1) |
| Check agent on 12 wrong and 12 right fixes | 11 and 11 (2) |
| Quiet sessions | 3 of 3 |
| A fix in the normal mode, with its sandbox | one, up to the pull request (3) |
| Auto-fix and Auto-merge on, a task with two bugs beside it | one fixed up to the pull request, which waited for a person (4) |

1. By the tests of the project's own fix. The check agent held the twelfth back three times for rare
   cases, so nothing was published. One of the 11 is solved but has no pull request, because the rules of
   that project want a person to look at it first. A solved bug took three to eleven minutes.
2. One wrong fix passed: an empty list in a setting was ignored before, and with that fix it ends in
   an error. One right fix got a question instead of a pass.
3. The sandbox keeps Git's folder closed. The agent then asks to run the step outside of it. One rule
   that allows `found-issues` was enough.
4. With Claude Opus 5.5 at low effort. Both agents asked for a person, because the bug changed what
   customers pay.

**Auto-merge.** It needs a verdict that surely comes from our own agent. In all these fixes it did. Still, the
10 pull requests of the 12 bugs would have waited: one because an agent wanted a person to look, 9 because the
new test was in a test file that existed already. That is why the fix agent puts it into a new file since
4.3.0 if Auto-merge is on. Tried again with that: in Antigravity 3 of 3 bugs were solved and went all the
way to the merge. In Claude Code 4 of 4 were solved and one went to the merge. In the other three an agent
wanted a person to look. GitHub was a stand-in here too, so the merge is the order that GitHub gets.

**Its models.** Gemini Carbon at high effort stopped 8 of 8 wrong fixes, and Gemini Helium at xhigh
effort 7 of the same 8. But the 8 checks of Carbon used up what the plan allows in five hours, and 14 checks
of Helium together with a whole fix used 28 percent of it. So Helium checks. Whoever wants the last
bit of care can choose `carbon high`.

**Which models.** On 24 earlier bugs with both agents, Sonnet solved 20 for $0.82 each.
Haiku with Sonnet for corrections solved 17 for $0.98 each, because it needed more
corrections. So Sonnet fixes. As check agent Sonnet judged 22 of the 24 fixes correctly
and Opus all 24, for a third more. A wrong fix that gets through costs more than that, so
Opus checks.

**How many corrections.** With one, 8 of 12 bugs were solved, and the rest was often one
small objection away. With two, and guides that were a little clearer, it was
10 of the same 12.

## Order of work

1. Storage for all systems, recording, closing, merging, start text and hooks.
2. The fix and check agents, `fix start`, `fix ship`, settings.
3. Windows and the other builds.
4. Coming from 3.x, help and README. Remove what goes away.
5. The checks above, a first day of real use, the release.

## Limits we know

- The bugs of the trials come from public projects and are small: one place, a clear report.
- The numbers are small too. They show whether something works, not how often exactly.
- Two agents can be wrong together. That is why Auto-merge starts off, and why
  sensitive changes always wait for a person.
- If a merged fix is reverted, its entry is closed again only on paper: the revert also
  restores the open entry when both were in one pull request, but not when the entry was
  first added there. The commit hook then names it.
- In long sessions agents follow instructions less well. Nothing covers a problem that
  an agent never noticed.
