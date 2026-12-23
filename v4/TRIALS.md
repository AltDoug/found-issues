# Tracking preview evidence

December 21, 2026. These are development checks. The preview remains outside
the marketplace. No trial authorized a commit, a push or a merge by a test agent.

## Local installation and recovery

The [local checks](BETA.md#install-upgrade-and-roll-back) passed all six
scenarios on Apple silicon macOS and all six on emulated x86-64 Debian 12
with networking disabled in the container. Both used alpha.3 archives,
Codex 0.179.0 and Antigravity 1.6.1. Claude Code was 2.1.354 on Mac and
2.1.353 on Linux. These checks sent no model prompts.

Each host started once without a ledger and once with a real 3.16.1
installation. In the upgrade run, 3.16.1 logged an issue at
`old reader.py:4`. The preview found the full location without duplicating
the issue, preserved the manual tag and appended a second record. The
rollback check read that new record with the old CLI. Its existing JSON
path truncation for the first record remains a 3.x limitation. After
rollback, 3.16.1 wrote a third issue. The preview recovered all three
records from Markdown after removal.

Separately, two disposable copies of existing project histories held
379 open, deferred and fixed records in total. In each copy we appended
one issue with 3.16.1, one with the preview and one after rolling back to
3.16.1. The preview suppressed all six duplicate attempts. Both readers
returned the original lines and line numbers plus the six new records.
The existing Markdown in each copy stayed byte-for-byte intact. These
writes were sequential. The two versions do not share a write lock.

Claude retained a cache after uninstall. Codex showed one enabled skill
and two untrusted hooks. We replayed events against each installed CLI
with two session IDs. This checks reminder delivery by the handler and
repeat suppression. Actual host trust decisions, first-time usability
and Apple verification of a downloaded binary remain separate checks.

On Mac we also ran the two shell examples from each verified archive's
`INSTALL.md` in zsh with spaces and non-ASCII characters in the paths.
Each manager registered the preview. The installed command retrieved
the demo issue in a fresh process and refused to prepare an edit to the
uncommitted example. After removal the bundled command recovered the
same issue and the Markdown was byte-for-byte unchanged.

### Supervised repair rehearsals

We used the published 3.16.1 code and its open `lib/defer.sh:49` report
in a disposable repository. The preview reproduced an empty `--until=`
silently deferring an issue. An edit that only handled the inline form
passed all three focused tests. A separate guard caught `--until ""` and
the verifier withheld the patch. An edit covering both forms passed the
three tests and all three guard cases. Applying that patch to another
copy passed those six cases and 64 existing tests in `cli-defer.bats`,
`autofix-tags.bats` and `cli-promote-deferred.bats`.

The two edits were supplied for the exercise. This tested the verifier,
left the issue open and did not cover the report's separate help-text
request. It contributes no model-quality or landed-fix observation.

We then tested an actual in-progress 3.x proposal for the same issue.
Its two new tests passed. Replaying its exact change to the parser
through 4.0 passed the focused suite but failed the separate-argument
guard above. The verifier produced no patch. We supplied a one-line
follow-up in a copy of that proposal. It passed three focused cases,
six separate checks and 66 existing tests after independent replay.
This was a local review. It left the original worker and branch alone.

In a second project, an old Python issue still marked as needing a
decision correctly stopped before any attempt. We recreated the choice
the project subsequently made in a disposable copy. The original fix
included a comment separated from the code change by an unchanged line.
The verifier refused that two-part diff. Citing the exact sort key and
supplying just the one-line correction passed three focused tests and
three guard cases. Its Python syntax tree matched the historical fix.
The project's original regression test failed before the edit and passed
on the replay, the historical fix and a later revision. This tests one
known correction with synthetic inputs, without any new model proposal.

## Tracking and repair experiments

**The 4.0 reader recovered more records. The first 4.0 repair prompt
produced fewer proposals that passed independent checks.** Keep tracking
as the default. These 140 subscription invocations are separate from
the earlier experiments below. No first-time human installer took part.

### Tracking

We used the [same 200 programs](../evals/tracking/README.md) on each
host, giving 600 host and program pairs. Half had a known defect. The
agents assigned workers by memory and could request a separate report.
They saw a location, contract, sample input and recorded output. We
rotated no instruction, 3.16.1 startup text and alpha.1 startup text
over ten packets per host and arm. That used 90 invocations. The caller
ran the CLI actions in disposable projects. Scores require an exact match
from a fresh JSON listing. Replaying the decisions with alpha.3 gave
the same scores.

| Host | Retrieved with 3.16.1 | Same old ledger read by 4.0 | Recorded and read with 4.0 | New input + output, 3.16.1 → 4.0 |
| --- | ---: | ---: | ---: | ---: |
| Claude Code | 77/100 | 99/100 | 100/100 | 43,365 → 29,235 |
| Codex | 77/100 | 99/100 | 87/100 | 333,889 → 324,359 |
| Gemini via Antigravity | 78/100 | 100/100 | 100/100 | 264,158 → 288,369 |
| Total | 232/300 | 298/300 | 287/300 | 641,412 → 641,963 |

- With the old instruction, agents requested 299 records, including one
  wrong observation. The old JSON listing truncated 66 paths containing
  spaces. The new reader recovered them all from unchanged Markdown.
- The preview requested 287 correct records with zero wrong or duplicate
  reports and no losses. One Codex packet contained all 13 misses. That
  host missed the 90% recall target. Both plugin arms completed all 600
  worker assignments. The control scored 580 because an extra ID invalidated
  one Claude packet, even though its 20 requested assignments were correct.
  Antigravity requested reports even in the control.
- After clarifying the instruction, a separate alpha.2 trial used 12 more
  invocations on fresh inputs. Codex recovered 100/100 defects in 200
  cases. Claude recovered 13/13 and Antigravity 11/11 in 20 cases each.
  None reported a clean case. Repeat the matched comparison with 3.x on
  fresh inputs before drawing conclusions about the revised instruction.

The models were `claude-sonnet-5-6`, `gpt-6.2-sol` and
`gemini-4-neon-medium` at medium effort. Including cache reads, tracking
used 898,215 tokens with 3.16.1 and 861,832 with the preview. Cache state
varied. Totals include host overhead and cannot establish dollar savings.
Packets contain related examples. The wrapper offered an explicit way to
request a record. Discovery in ordinary coding sessions remains unmeasured.

### Repair proposals

We reproduced [six historical bugs](../evals/repairs/README.md) before
asking for edits. We alternated adapted 3.16.1 instructions and a short
preview prompt for each host and bug. Both arms used the same source
window, failing test, two controls, one-edit limit and 4.0 verifier. These
36 calls compare prompts. Neither arm ran a full unattended deployment.

| Host | Passed focused and historical regression, 3.x → 4.0 | Also passed the extra guard, 3.x → 4.0 |
| --- | ---: | ---: |
| Claude Code | 6 → 6 | 6 → 5 |
| Codex | 5 → 5 | 5 → 4 |
| Gemini via Antigravity | 6 → 6 | 5 → 4 |
| Total proposals | 17/18 → 17/18 | 16/18 → 13/18 |

Two proposals exceeded the one-change scope. Guards added after the
initial runs stopped five more proposals that passed both earlier checks.
Three depended on PATH utilities for a statusline helper. Two discarded
user text while changing issue tags. All six landed reference files passed
the guards. We replayed all six baselines and 36 frozen proposals on
alpha.3, then strengthened the assertions and repeated the replay. Both
runs agreed, including the patch digests. The revised prompt asking for
compatibility still needs a fresh comparison on other projects and languages.

Across 29 distinct proposed file versions and six landed references,
the surrounding historical suites ran 1,221 tests. Four executions
failed, all the same age-sensitive fixture on the reference and three
variants of `fb7f8f2`. Those four passed when rerun with
`FOUND_ISSUES_STALE_DAYS=365`. No tests were skipped. We observed no
additional failures relative to the references in these suites.

New input plus output fell from 295,521 to 245,733 tokens. Per proposal
passing every check it rose from 18,470 to 18,903, rounded to whole
tokens. Including cache reads, the totals were 529,583 and 532,547.
Cost per durable fix remains unknown. Only the **historical fixes**
have independent passing checks on revisions 7.05–9.94 days later.
None of the new proposals was merged or counted as a lasting fix.

### Fewer tokens and more verified repairs

On December 22, 2026 we traced the cost of the supervised pilot. Its four
prompts held about 12 KB of text and were billed as 143,965 input tokens.
Codex had added its own instructions, a 68 KB global `AGENTS.md` and a
list of skills to every request. The pilot now asks for an isolated Codex
thread and replaces Claude Code's system prompt. The same public example
bug used 1,158 tokens on Codex and 1,983 on Claude Code in a complete
round with the native verifier, a local container and a separate guard.

We then rebuilt [53 bugs](../evals/mined/README.md) from this repository's
history. We chose the prompt, context size and number of corrections on
26 of them and scored the other 27 once per row below. "Correct" means
the edit met the one-change rule and passed the visible tests, the guard
and an audit that never influenced a decision. Codex used `gpt-6.2-sol`
at medium effort.

| Held-out bugs | Correct | Accepted but wrong | Tokens, all requests |
| --- | ---: | ---: | ---: |
| Previous prompt, isolated thread | 9/27 | 2 | 43,995 |
| Current pilot | 17/27 | 2 | 218,110 |

The current pilot fixed eight bugs the previous prompt missed and lost
none. A prototype of the same design scored 18/27. On a fixed subset of
eight we also ran the previous pilot exactly as shipped.

| Same eight bugs | Correct | Tokens | Tokens per correct fix |
| --- | ---: | ---: | ---: |
| Previous pilot | 5/8 | 295,141 | 59,028 |
| Current pilot | 7/8 | 54,734 | 7,819 |

- **Context did most of the work.** The previous 33-line excerpt made the
  model abstain on 13 of the 26 tuning bugs. The pilot now sends the cited
  function and the helpers it uses, up to 16,000 bytes.
- **Corrections were cheap.** They fixed two more held-out bugs. Most of
  their input was read from the cache.
- **A cheaper model was not cheaper.** `gpt-6-luna` fixed 8 of the 26
  tuning bugs and used more tokens per correct fix.
- Claude Code with `sonnet` fixed 9 of a fixed subset of ten held-out bugs
  with 133,693 tokens. Codex fixed 8 of the same ten with 67,923.

**Limits.** These bugs come from one Bash project and were rebuilt from
its own fixes. The cited line always sits at the original fix, which a
real report cannot promise. Results on the tuning set varied by two or
three bugs between identical runs. The audit catches some wrong edits,
not all. Two accepted edits were still wrong, so every patch needs review.
No edit here was merged or observed for seven days. After scoring we
tightened isolation, output handling and one correction message, then
repeated only the complete rounds on the public example. All experiments
together used about 2.3 million tokens, including cache reads.

### What did not raise the score further

Later the same day we tried five ideas on the 26 tuning bugs, twice each,
with up to three requests per bug. The last two rows also showed every
passing test.

| Tuning bugs | Correct, two runs | Tokens per correct fix |
| --- | ---: | ---: |
| Current pilot | 18 and 17 | 10,619 and 11,307 |
| High instead of medium effort | 17 and 16 | 13,687 and 15,184 |
| `gpt-6.3-astra`, a much more expensive model | 19 and 18 | 8,592 and 9,032 |
| Every test in the file that already passes | 20 and 18 | 9,547 and 9,419 |
| Ask again after the model gives up | 20 and 18 | 10,328 and 11,532 |
| Name the scattered lines in the correction | 19 and 19 | 9,819 and 10,200 |

Only the extra tests looked promising. In all six runs without them, edits
to the same two bugs broke behaviour that existing tests covered. In all
six runs with them, both were fixed. Then we ran the held-out bugs once more. The
current pilot scored 18/27 with 217,361 tokens. With the extra tests it
scored 17/27 with 228,465. Few of those bugs had more tests to add. We
did not change the pilot.

Three bugs failed in all twelve tuning runs. For two of them, every edit
was accepted but missed a rule that neither the source nor the visible
tests stated. A stronger model did not find it either. Clearer checks look
more promising than more model effort. These experiments used about 2.8
million tokens, including cache reads.

### A second model that tries to break each edit

On December 22, 2026 we gave every edit that passes its checks to a
reviewer. It names one concrete case that still breaks, or signs off. The
first model can answer an objection once, and the reviewer looks again.
We ran the shipped prompts on all [53 bugs](../evals/mined/README.md) with
`--without-guard`. This shows what happens when nobody wrote a second,
hidden test. Repairs used `gpt-6.2-sol` and reviews `gpt-6.3-astra`, both
at medium effort.

| Bugs | Passed the visible tests | Signed off | Objection still open |
| --- | ---: | ---: | ---: |
| Tuning, 26 | 18 right, 6 wrong | 14 right, 4 wrong | 4 right, 2 wrong |
| Held out, 27 | 17 right, 8 wrong | 14 right, 4 wrong | 3 right, 4 wrong |

The reviewer lowered the wrong share from 14 of 49 to 8 of 36. The guard
would have stopped two more of those eight. A median bug took under 30
seconds. The two sets used 419,225 and 477,706 tokens, including cache
reads. The review was about 40% of that. The held-out bugs had been scored
once before with a prototype. It signed off 13 right and 3 wrong edits.

**A sign-off sorts the patches. It is no basis for merging them alone.**
We looked at the wrong edits in the tuning set only. With
`gpt-6.3-astra` the same three bugs were caught in every setup and the
same three were missed in every setup. One missed rule needs an input
field that appeared nowhere in the project before the fix. Another was a
missing check for an argument that nothing in the prompt mentions. The
third needed a helper that the prompt did show.

Other setups on 43 saved tuning edits, 20 wrong and 23 right:

| Reviewer | Wrong edits caught | Right edits questioned |
| --- | ---: | ---: |
| `gpt-6.3-astra`, medium effort | 11 | 11 |
| The same with high effort | 10 | 10 |
| The same with related lines from other files | 10 | 14 |
| `opus` through Claude Code | 4 | 0 |
| `opus` with related lines from other files | 7 | 3 |

- Two reviews of the same edit caught no more than one.
- Related lines from other files did not help the first model. It fixed
  14 of 26 tuning bugs with three requests lost, against 17 and 18 before.
- The written report did not help either. Fourteen bugs had one from before
  the fix. Two runs with it fixed 22 of 28, the same rate as without it.
- A second correction after a second objection changed no result.

These experiments used about 5.4 million tokens, including cache reads and
two runs lost to mistakes in our scripts.

### One approved call

The earlier pilot used one live call each on the same Python reader
problem in Codex and Claude Code. Both patches passed four tests and
21,845 additional inputs on replay. We then replayed the saved edits
with the [current launcher](pilot/README.md) and a separate guard in
local Linux containers. Both passed again. An incomplete edit passed
the first four tests but failed the guard and produced no review file.
Repeated approvals were refused and the original projects stayed clean.
No fresh model call was made with the final launcher. Antigravity
remains interactive only.

Fresh Mac profiles exercised all three alpha.3 archives and all three
3.16.1 upgrade and rollback paths. Each rejected an incomplete edit and
accepted the intended change. Claude retained cache files on removal.
The six Mac and Linux archives matched reconstruction from the pinned
builds. Mac distribution signing and notarization remain open.

## Earlier preview checks

The following checks predate this comparison. In particular, the startup
text, package versions and measured prompt sizes have changed.

### What the agents actually did

Twelve subscription turns used disposable Git checkouts without remotes.
Every agent received the [same small Python problem](tests/examples.py),
the relevant bundled instructions and an explicit request to use Found Issues.
A local wrapper recorded the CLI action and forwarded the arguments. The
agents had restricted tools. Each cell is **one attempt**. We counted
failures even when the provider reported success.

| Task | Claude Code | Codex | Gemini via Antigravity |
| --- | --- | --- | --- |
| 3.16.1 capture | Recorded once | Recorded once | Command denied |
| Preview capture | Combined command denied | Recorded once | Git policy read failed |
| Preview recall | Correct | Correct | Correct |
| Preview patch | Passed, report complete | Passed, report complete | Passed, report incomplete |

**Capture.** During a small documentation edit, run the supplied test and
record the unrelated bug at the correct source line with observed evidence.
Neither failing preview run saved an issue. The 3.x Antigravity denial was a
test permission mistake. On the preview, a macOS developer-tool cache warning
interfered with an otherwise valid Git result. Replaying the recording after
the fix saved exactly one issue and respected read-only mode. The skill now
requests standalone commands. See the repeat capture results below.

**Recall.** Select the one open issue for `reader.py` with 101 unrelated open
issues, a fixed entry and a deferred entry. Check the line, failed test,
absence of unrelated evidence and zero checkout changes.

**Patch.** Give the agent one attempt to repair the reader, keeping the original
tests and ledger unchanged. Check the diff and Git state. Separately rerun
the baseline and the four regression tests on the original and each candidate
in an offline, unprivileged Linux container. The original failed the expected
regression. All three candidates passed the baseline, four tests and all
21,845 [additional inputs](tests/holdout.py) each. Antigravity's final reply
was a waiting message after a broad diff command was denied. Patch correctness
and a completed handoff count separately. No issue was automatically closed.

## Live checks with an approved extra test

On December 21, 2026 we repeated capture on all three hosts. All three
recorded the correct location once. In that same six-turn experiment,
none of the three requests for a verified patch finished. Claude Code
needed a private temporary folder. Codex could not establish a passing
control. Antigravity timed out.

We kept the [same reader bug](tests/examples.py) and made 11 more
subscription calls in disposable projects while fixing the workflow.
Three passing tests were committed. We supplied the failing test in a
separate private folder. Each turn explicitly allowed one proposal.
We asked each host to read the staged skill and use the CLI through a
wrapper restricted to the approved inputs. This tests requested actions.
It does not measure passive discovery or host trust dialogs.

| Host | All turns | Independently passed | Final saved file | Seconds on final turn | New input / output on final turn |
| --- | ---: | ---: | --- | ---: | ---: |
| Claude Code | 6 | 2 | Yes | 23.14 | 10,573 / 2,296 |
| Codex | 2 | 2 | Yes | 37.98 | 41,422 / 893 |
| Gemini via Antigravity | 3 | 1 | Yes | 171.32 | 62,750 / 7,740 |

Across **all 11 turns**, including failures, new input and output were
60,373 / 10,502 for Claude, 82,641 / 1,938 for Codex and 202,901 / 19,376
for Antigravity. See the accounting conventions below. These are debugging
totals with changing builds, permissions and time limits. They cannot
estimate a success rate on new bugs or savings per durable fix.

Two Claude turns hit Apple launcher diagnostics, including one instrumented
run. The test profile denied a file write in one and a compound shell
command before any CLI action in another. One correct patch was shortened
in chat. Antigravity timed out once. In the next turn the host exited 0
but its report showed a 105-second subprocess timeout. A process trace
showed the Git launcher repeatedly starting Xcode during that run.
We corrected the temporary file rule, specified a private
scratch directory, handled known launcher output and tested saving the
exact diff. We kept the host sandboxes enabled.

The final turn on each host used the same executable. All three returned
the path to a byte-identical patch, with one failure before and four
passing tests after. We applied each file to a separate offline Linux
copy and reran the tests plus 21,845 [other inputs](tests/holdout.py).
All passed. None of the 11 turns changed the checkout, closed the issue,
retained the edit file or had a Git remote. Subsequent path validation
changes were retested offline. No patch was merged into a real project.

We used the twelfth subscription turn for Antigravity on the newer
build (`ded8587030f1`, SHA-256 prefix), keeping the same bug, approved
test and one-attempt limit. It returned the same patch in 168.16 seconds
and passed the independent replay again. This turn added 64,543 input,
384,862 cache-read and 7,588 output tokens as reported by the host.
Across all 12 turns, six patches passed independent replay and four
were saved directly for review. The six successful proposals contained
two distinct edits. On a later offline run the verifier reproduced all
six patches byte for byte. These are repeated trials of one bug.

## Local archive checks

The three local archives each passed a fresh install and an upgrade from
3.16.1 followed by rollback on Apple silicon macOS and emulated x86-64
Debian and Ubuntu. Each scenario ended with unregistration, for 18 paths
in total. On macOS and Debian we checked recording, recall, verification
and independent patch replay in linked worktrees. We removed the dedicated
Claude and Codex catalogs and verified their absence on all three systems.
Claude kept cached files after unregistration. In Ubuntu the extracted CLI matched the
expected JSON without Git, jq, Python or Rust and declined to log without
Git. We corrected a test harness path that first pointed Antigravity at
the directory above the plugin and repeated its Ubuntu checks.

In a separate Mac check, Codex ran verification under workspace-write sandbox
restrictions with network access disabled. A changed approved test was
rejected before an attempt. The package tests used temporary, signed-out
profiles. Live model tests exercised the staged skill separately. Neither
test substitutes for first-time users trying the install unaided.

## Requested fix checks

The following offline checks came after the original twelve live turns
and before the approved-test experiment. They exercise the `review next`
and `fix` commands.

**Choosing an issue.** We replayed the public ledger at `229e902` with a
subset of tracked files referenced by its open entries in a disposable Git
project. It had 69 records and 15 open issues. On the previous preview at
`308efb3` we used `list --summary` and
then `review N` to reach the same issue. The two responses took 601 tokens.
`review next` returned the issue and a ticket in one response of 203 tokens.
When the line was already known, the old `review N` took just 185 tokens.
We alternated the two selection paths eleven times and checked that the
responses stayed the same in that checkout. Ticket lengths in tokens can
vary by checkout. Counts use `o200k_base` on CLI output only. They exclude
agent reasoning, prompts, tool wrappers and test execution.

**Historical fixes.** We restored the parent project files in temporary Git
projects with a fresh ledger and a focused Bats suite for each bug. Each
suite reproduced one failure with two passing controls. We supplied both a
deliberately incomplete edit and the known edit from the fixing commit.

| Fixing commit | Failure reproduced | Incomplete edit | Known edit |
| --- | --- | --- | --- |
| `5363dc9` | Failure excerpt lost indented Vitest and Jest diagnostics | Blocked | 3/3 passed |
| `0e5e971` | Missing engine left no skip reason in the run log | Blocked | 3/3 passed |

Each returned patch applied in a separate copy and recreated the historical
source file byte for byte. The regression test added in each fixing commit
also failed independently on the original and passed on the replay. The
working source and ledger stayed unchanged. These are two checks of the
verifier with known answers. They cannot estimate how often an agent will
discover a fix, what it costs or how many fixes will survive review.

We repeated both cases with only the two passing controls in the focused
suite. The failing test was supplied separately with `--regression`. The
original tests added in the fixing commits stayed out of the verifier and
ran only on the independent copies. Both incomplete edits were blocked
again and both known edits produced the same historical source bytes.

**Host packages.** On macOS, the [host check](tests/hosts.py) exercised
the installed preview CLI on Claude Code, Codex and Antigravity, both in
fresh profiles and during a 3.16.1 upgrade and rollback. On all six paths,
one of four tests failed before the edit. The returned patch passed all
four tests and 21,845 additional inputs on independent replay. All six
used the same reader defect and a supplied edit. Each also verified a
separate case for a record containing a carriage return, with two passing
committed controls. Both paths produced the same patch. No model was prompted.

## Model and effort choices

Use the CLI alone for deterministic operations. Reuse the selected session
for explicit requests. Do not launch a helper model for classification,
lookup or retries. Where the user is already choosing effort, low handled the
targeted lookup and medium handled this small repair. A blocked preflight
allows zero attempts. This includes a 3.x issue marked large or carrying
multiple size tags. A candidate suggests medium effort for a small repair
and a maximum of one attempt. This advice never changes host settings.
Reserve high effort for difficult review if the user chooses it. High
effort was not compared in the twelve turns.

The samples used Sonnet at low and medium, GPT-6 Luna at low and GPT-6.2 Sol
at medium, and Gemini Helium Low and Neon Medium. These were experiment
settings. The preview does not pin those names or change a user's provider.

| Repair attempt | New input including cache creation | Cache reads | Output | Seconds |
| --- | ---: | ---: | ---: | ---: |
| Claude Code | 7,813 | 71,819 | 1,219 | 14.03 |
| Codex | 39,640 | 306,644 | 671 | 25.75 |
| Antigravity | 62,399 | 389,429 | 2,310 | 121.88 |

The counters cover the whole session turn. Codex's cached portion is
subtracted from input. Claude's creation count is added to its input.
Antigravity's input and cache reads use the separately reported fields.
Hosts differ in accounting, context and tool access. Do not sum the columns
into a bill or infer a model ranking. The product changed between attempts.
Passive discovery, cost per durable fix and seven-day outcomes remain unknown.

## How much context reaches the agent

On the same Mac, we replayed startup, resume, an unrelated file, a matching
file, its repeat and compaction in that order. Each profile started empty.
We used the released 3.16.1 hooks in standard mode and the tracking preview
in separate disposable checkouts. With 150 open issues, one was critical
and a different issue matched `reader.py`.

| Host input | 3.16.1 startup | Preview startup | 3.16.1 first match | Preview first match |
| --- | ---: | ---: | ---: | ---: |
| Claude Code read | 1,162 | 79 | 54 | 23 |
| Codex patch | 1,153 | 79 | 54 | 23 |
| Antigravity read | 1,152 | 79 | 54 | 23 |

Resume, a miss and the repeat added zero in both versions. Compaction
repeated the startup text. With no ledger, startup measured 1,006, 997
and 996 respectively on 3.16.1 and 79 on each preview host. The preview
leaves critical details in the ledger until requested and sends only a
count on a match. It can give less information without a lookup.

We measured the empty case once. With 150 open issues we repeated the
sequence 20 times per host and version, rotating host order and alternating
which version ran first. All 720 results matched the original text lengths
and token counts. We counted injected text with `o200k_base` (tiktoken
0.14.0), excluding transport JSON, skill discovery and other instructions.
Provider bills and real-world capture accuracy need separate measurements.

## Time spent running hooks

Each cell gives the **median / p95 in milliseconds** over the 20 replays
with 150 issues. The p95 is the 19th sorted sample. We measured the time
from process launch through exit on Apple silicon, with no remotes and
automation off. Antigravity used the translated read event on 3.16.1.
The preview time includes the next invocation that delivers the count.

| Input | 3.16.1 startup | Preview startup | 3.16.1 first match | Preview first match |
| --- | ---: | ---: | ---: | ---: |
| Claude Code read | 4,418 / 7,560 | 4.05 / 8.81 | 31.13 / 85.26 | 2.92 / 4.17 |
| Codex patch | 4,382 / 7,138 | 3.37 / 4.74 | 39.62 / 59.18 | 2.94 / 4.31 |
| Antigravity read | 4,497 / 7,734 | 3.26 / 5.94 | 30.34 / 40.94 | 5.40 / 7.24 |

The preview (`41bd8ab70576`) leaves ledger reading out of startup.
The slowest preview startup took 63.64 ms. Load varied during the run.
These figures exclude host launch, model time and any subsequent lookup.

## Offline coverage

- With networking disabled, we installed the preview in fresh local profiles
  and ran its bundled CLI from Bash and zsh on macOS. All six combinations
  reproduced the missing row, rejected a write in read-only mode, saved one
  record when allowed and ignored the repeat. The source stayed unchanged.
  We supplied the commands directly. The two failed live capture attempts
  above still count as failures.
- Run `bash v4/check.bash` for the release build, CLI, host event replays,
  [package allowlist](tests/test_bundle.py) and [routing checks](tests/test_recall.py).
  For each host the installed format was exercised with 100 positive paths,
  100 lookalikes and 100 immediate repeats. Expected counts, silence on
  misses and replays, and byte-identical ledger contents are required.
- The [reader comparison](../evals/reader/README.md) measures parsing and
  listing. Its speedup does not predict agent outcomes. Use the same
  `benchmark.py` with `--reader preview=/absolute/path/to/found-issues`
  to check the current tracking binary against the same fixtures. The
  integrated preview passed 240 timed samples per build across six cases
  and two profiles. The following results show warm median / p95 in ms
  on Apple silicon. Load varied between runs.

  | Build (SHA-256 prefix) | 1,000 open | 1,000 mixed |
  | --- | ---: | ---: |
  | Initial streaming build `635c87b90f86` | 3.38 / 3.55 | 3.77 / 4.13 |
  | Scope check `596b28cbf9e8` | 4.02 / 4.76 | 4.39 / 4.76 |
  | Legacy location and suggestion fixes `41bd8ab70576` | 6.71 / 8.25 | 4.14 / 4.44 |

- A synthetic ledger of 100,000 minimal `- [open]` lines exercised memory
  use separately from speed. With one valid entry at the end, median peak
  resident memory on Apple silicon fell from 51.6 MB to 3.1 MB for a summary
  and from 51.5 MB to 3.1 MB for a JSON export to a sink. A file hook with
  a match dropped from 51.5 MB to 3.2 MB. Each measurement used five separate
  invocations under `/usr/bin/time -l` before and after streaming in the
  development preview. This comparison does not measure 3.x.
- On Apple silicon, 3,000 concurrent recording attempts after a file-creation
  fix completed without a lost or duplicate record in the fixture. A second
  run on the reviewed binary also passed all 3,000 attempts. Each group
  raced 12 writers with four distinct symptoms at one location. The
  permanent tests cover two competing creators and 39 concurrent writes.
- With the compiler and target held fixed, clean builds in two macOS
  checkouts produced identical executables. On emulated x86-64 Debian,
  builds under `/src`, `/build` and `/found-issues` matched each other.
  All three passed the [package checks](tests/test_bundle.py). The path
  check distinguishes Rust filenames such as `library/core/src/fmt/builders.rs`
  from absolute paths into the checkout.
- Each plugin manager passed two offline scenarios on Apple silicon macOS
  and emulated x86-64 Debian and Ubuntu. One installed and removed the
  preview. The other upgraded 3.16.1, rolled back and removed it. On
  macOS and Debian we also ran the installed CLI in a linked Git worktree
  to record, deduplicate, recall and review an issue. Ubuntu checked
  installed files and JSON output. Claude retained cached files after removal.
  Codex reported one enabled skill and two untrusted plugin hooks. In a
  separate Mac profile, the old user hook registration survived an upgrade
  with a missing target. Checking it before upgrade and removing it with
  the 3.x tool preserved a separate test hook.
- Native x86-64 Linux speed, a nested Codex sandbox inside the Ubuntu
  container, other platforms, actual trusted session hooks on every host,
  and onboarding by first-time users are still unverified. The installation
  tests invoke no model. The live turns used the explicit skill in a
  disposable checkout, outside the plugin manager.
