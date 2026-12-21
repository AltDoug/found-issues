# Tracking preview evidence

December 21, 2026. These are development checks. The preview remains outside
the marketplace. No trial authorized a commit, a push or a merge by a test agent.

## What the agents actually did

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
