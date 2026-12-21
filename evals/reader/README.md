# Found Issues 4.0.0 reader trial

**Decision, 2026-12-21.** Continue testing Rust for read-only listing.
Both candidates beat the 200 ms median target for 1,000 plain open issues on
Apple silicon. The annotated workload separated them. Batched Bash took
870 ms and Rust took 4.16 ms. Bash has the smaller package and reuses the
[existing parser](../../lib/parse-entries.sh). Rust keeps the same speed
range across both workloads and can run with no shell on the search path.

The shipped [CLI](../../bin/found-issues), commands, hooks, installer and
automation are unchanged. These executables only read Markdown. They cannot
write issues, run a model, start jobs, approve a fix or merge code.

## Try it from the repository root

Development checks need Python 3.9+, Git, the [usual shell tools](../../README.md),
Rust 1.80+ with Cargo, rustfmt and Clippy. Cargo may fetch the locked crates
on the first build. Run the check on macOS or Linux.

The [Rust reader](../../v4/reader) lives inside the preview so Cargo can
use a relative path when identifying the dependency. Its separate lockfile
keeps the standalone trial buildable with Rust 1.80.

```sh
bash evals/reader/check.bash
reader=evals/reader/rust/target/release/found-issues-reader
"$reader" list --summary
"$reader" list --summary --path src/example.py
"$reader" list --json --status=all
```

If you set `CARGO_TARGET_DIR`, look for the executable in its `release`
directory. The Rust binary needs the matching operating system, CPU and
system libraries. It invokes no external programs.

- **Full records.** `list --json` defaults to open. `--status` accepts
  `open`, `deferred`, `fixed` or `all`. It preserves the
  [3.x behavior](../../lib/list-status.sh) of ignoring `--path`. It uses
  `--cwd`, then `CLAUDE_PROJECT_DIR`, then the current directory.
- **A short answer.** `list --summary` counts all matching open issues and
  unanswered decisions. It returns at most five items, ranks critical issues
  first within each group, puts held and waiting issues last and reports how
  many it omitted. Paths and symptoms end in an ellipsis when clipped. The
  tests enforce a 4,096-byte limit including JSON escapes. Unknown statuses
  and conflicts produce counts for the whole ledger even with a path filter.
- **File recall.** Use the summary with an exact repo-relative `--path`.
  It uses the current directory or an explicit `--cwd`, ignores a stale host
  project variable and rejects ledger links outside the containing project.
  It matches the full unnumbered location, including spaces, except for a
  legacy `~range` qualifier. The full JSON format keeps its first-token
  convention for unnumbered locations.
- **Legacy labels.** When a location like `reader.py:lines` could also mean
  a repository and file, the summary keeps the original token in `label`.
  The path and line stay null. A label cannot match a file or qualify an
  issue for repair. Full JSON keeps the original 27 fields.
- **Safety.** Suggestions stay separate from confirmed links. A summary
  can omit evidence and must never authorize an action.

### Deliberate compatibility corrections

Five [candidate checks](test_reader.py) are skipped on 3.16.1. The shared
control-character test also pins the different expected text for each version.

| Case | Observed on 3.16.1 on macOS | Both trials |
| --- | --- | --- |
| `src/b c:2` | The path becomes `src/b` | Retain the complete path and line |
| `(verified: ai)` in prose | Looks verified | Read verification, fixed date, rename and mute flags only from trailing metadata |
| Symlink into a nested checkout | Can inherit the parent ledger | Walk physical parents and stop at the Git boundary |
| Omitted location | The dash becomes a path and the symptom disappears | Use a null path and retain symptom, links and holds |
| Embedded NUL or escape | Can truncate prose or join fragments into a confirmed PR | Represent embedded controls with U+FFFD and preserve neighboring records |

Tabs, line endings and a final CR after a missing LF are handled separately.
The summary also distinguishes `src/a:13 file.py` from line 13 of `src/a`.
For `src/a:37 + src/b:134`, the full JSON keeps the first location as in
3.16.1. A file lookup won't guess which location to use. A literal `(`
inside a suggestion stays out of the symptom used for duplicate checks.
An old closure note containing explanatory prose and nested parentheses
can leave verification unknown. The status and original text remain available.

On the synthetic 1,000-open ledger, full JSON was 489,259 bytes. The summary
was 689 bytes including `omitted: 995`. Asking for `src/p100.py` returned
184 bytes. A separate warm run on 10,000 open issues returned a 691-byte
summary in 4.90 ms at the median and 5.44 ms at p95 over 20 commands.
Actual token charges and verified fix rates remain unmeasured by this trial.

## Repeat the comparison

Keep the baseline script and libraries together. Run from a checkout that
has the pinned commit. The full baseline run can take over 30 minutes.

```sh
set -e
tmp=$(mktemp -d)
git archive 229e9022c04aa5ddf634ace139e5507312a9f7c5 bin lib .claude-plugin > "$tmp/base.tar"
tar -xf "$tmp/base.tar" -C "$tmp"
python3 -B evals/reader/benchmark.py --samples 20 \
  --reader "release=$tmp/bin/found-issues" \
  --reader bash=evals/reader/optimized.bash \
  --reader "rust=$reader" \
  --cases 0 1 mixed 200 1000 mixed1000 > "$tmp/results.jsonl"
wc -l "$tmp/results.jsonl"
```

Expect 36 rows. Each stores executable and fixture SHA-256, executable size,
platform, peak RSS, every time and the two statistics. The harness checks
for changed or duplicate executables. Keep the shell libraries pinned too.
The [independent fixtures](fixtures.py) specify all 27 fields, types, nulls,
raw text, order and physical line numbers. An error, stderr, a changed ledger
or the wrong records fail the run. Discard partial files after a failed run.

The mixed case uses `--status=all`. Each 14-line block contains five records
across three statuses, two symptoms at the same location, a range, quotes,
Unicode, a tab, annotations, a note, a conflict and an unknown status. The
last line has no terminator. The large case repeats this block 200 times.

### Measured results

Apple M5 Max, macOS 27.3 arm64, Bash 5.3.20, Python 3.15.3, Rust 1.100.1
with `cargo build --locked --release`. Each cell is **median / p95 in ms**
for 20 whole commands. Order rotates. Fresh uses a new home per command.
Warm reuses a private home after one untimed run. Both launch a new process.
Disk caches remain intact. Timing covers launch through complete stdout to
a temporary file and exit. Validation follows outside the timer. The p95
is the 19th sorted sample. Host startup and the status counter are excluded.

| Ledger | Profile | 3.16.1 | Batched Bash | Installed Rust |
| --- | --- | ---: | ---: | ---: |
| Empty | fresh | 31.53 / 35.21 | 22.60 / 23.89 | 2.85 / 4.05 |
| Empty | warm | 31.46 / 32.82 | 20.91 / 24.05 | 3.03 / 3.49 |
| 1 open | fresh | 55.64 / 61.28 | 21.76 / 24.06 | 2.94 / 3.45 |
| 1 open | warm | 56.85 / 62.45 | 21.57 / 26.83 | 3.05 / 3.82 |
| 5 mixed | fresh | 153.60 / 171.41 | 26.33 / 29.83 | 3.12 / 3.40 |
| 5 mixed | warm | 157.93 / 164.39 | 26.56 / 29.06 | 3.01 / 3.43 |
| 200 open | fresh | 5316.98 / 5616.18 | 33.77 / 38.07 | 3.30 / 4.06 |
| 200 open | warm | 4564.30 / 4744.11 | 30.01 / 32.66 | 2.98 / 3.31 |
| 1,000 open | fresh | 22538.68 / 24686.14 | 70.94 / 80.19 | 3.80 / 4.51 |
| 1,000 open | warm | 22837.41 / 24389.29 | 70.43 / 74.85 | 3.82 / 4.12 |
| 1,000 mixed | fresh | 22075.10 / 24332.17 | 925.23 / 1026.15 | 4.08 / 4.82 |
| 1,000 mixed | warm | 19265.33 / 20726.61 | 870.37 / 913.80 | 4.16 / 4.57 |

The installed preview reader (`c5bb653d9224`, SHA-256 prefix) took about
1/5,979 of the release time and 1/18.4 of the batched Bash time for the warm
1,000-open command. For 1,000 mixed issues the ratios were 1/4,635 and
1/209. These ratios apply to the full JSON command and these builds only.
They do not measure agent latency, token use or fixes.

| Reader | Uncompressed files measured | Peak RSS, warm 1,000 open |
| --- | ---: | ---: |
| 3.16.1 script and all `lib/*.sh` | 766,139 B | 8,978,432 B |
| Bash script and `lib/parse-entries.sh` | 47,620 B | 10,289,152 B |
| Installed Rust binary | 427,712 B | 2,605,056 B |

RSS is the highest per-command `wait4` result in the cell. Concurrent child
process memory is not summed. The 3.16.1 size includes code for other
commands. System tools and shared libraries are excluded throughout.

After the location and suggestion fixes we repeated the six cases with
20 samples per profile. Both candidates passed all 240 samples each.
For 1,000 open entries the warm median / p95 was 100.61 / 113.39 ms for
batched Bash and 6.53 / 8.18 ms for Rust. For 1,000 mixed entries it was
888.12 / 945.82 ms and 3.95 / 4.39 ms respectively. The release was only
timed in the original comparison above.

## Installation and host boundaries

[Package tests](test_package.py) stage a local artifact in a disposable
profile, verify the expected digest and a known answer, then replace the
test command. They exercise a real linked Git worktree, a compiler-free
PATH, bad updates, rollback and removal. The digest comes from the trusted
local build. Public distribution will need an independent trust source.

[host_fixture.py](host_fixture.py) builds six files for a disposable profile.
Use a new directory per host. The fixture version `4.0.0-alpha.0` is local.
Keep these fixtures out of real marketplaces and user profiles.

```sh
digest=$(python3 -c 'from hashlib import sha256; import sys; print(sha256(open(sys.argv[1],"rb").read()).hexdigest())' "$reader")
trial=$(mktemp -d)
for host in claude codex agy; do
  python3 -B evals/reader/host_fixture.py "$host" "$reader" "$digest" "$trial/$host"
done
```

In separate empty profiles on Apple silicon and emulated x86-64 Ubuntu
24.04.5, each host installed one skill, zero agents and zero hooks. All six
files matched the source digests. The installed readers returned identical
summaries and full JSON for the small mixed fixture. On the Mac each passed
100 exact file requests and excluded all 100 lookalikes.

| Host | Observed in the isolated profile |
| --- | --- |
| Claude Code 2.1.353 | Strict directory validation, marketplace install and `plugin details` showed `inbox`. A disposable `--init-only` setup hook ran the installed binary. |
| Codex 0.179.0 | Local marketplace install and `skills/list` showed one enabled `found-issues:fi`. The Mac sandbox ran the installed binary. |
| Antigravity 1.6.1 | Native manifest installed as `found-issues`. Strict validation had zero findings. The binary ran directly from the reported plugin path. |

Claude estimated ~28 always-on tokens for this single skill versus ~751
for the full 3.16.1 package. Their feature sets differ. This measures
discovery overhead only. No live model turn, automatic recall hook, consent
flow or unattended work ran in any of these tests.

We switched between two local test builds and back, then removed each plugin.
The registered version, binary digest and handling of a locationless hold
changed together. This covered an alternate Codex home, a linked Mac worktree
and paths with spaces. Every ledger stayed byte-identical. Claude Code kept
cached files after unregistering, so file presence alone cannot prove a plugin
is installed. These checks cover the trial packages only. A 3.x upgrade with
existing settings and in-flight work still needs its own migration tests.

The Linux binary built with Rust 1.80.1. The test containers had networking
disabled, an unprivileged user and no Git, jq, Python or compiler on PATH.
Codex discovered the skill and the installed command ran directly. Its
nested sandbox could not create a user namespace. Native Linux host checks
and real model turns remain outstanding.

Keep the released reader selected until both targets pass the speed,
compatibility and installation checks and a user can ask for a result
through each host. Later increments cover quiet tracking, proof of a fix
and separate opt-ins for unattended jobs and merges, including one
confirmation per previously enabled repo.
