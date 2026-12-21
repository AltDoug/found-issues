# Found Issues 4.0.0 reader trial

**Decision, 21 December 2026.** Continue testing Rust for read-only listing.
Both candidates beat the 200 ms median target for 1,000 plain open issues on
Apple silicon. The annotated workload separated them. Batched Bash took
966 ms and Rust took 4.47 ms. Bash has the smaller package and reuses the
[existing parser](../../lib/parse-entries.sh). Rust keeps the same speed
range across both workloads and can run with no shell on the search path.

The shipped [CLI](../../bin/found-issues), commands, hooks, installer and
automation are unchanged. These executables only read Markdown. They cannot
write issues, run a model, start jobs, approve a fix or merge code.

## Try it from the repository root

Development checks need Python 3.9+, Git, the [usual shell tools](../../README.md),
Rust 1.80+ with Cargo, rustfmt and Clippy. Cargo may fetch the locked crates
on the first build. Run the check on macOS or Linux.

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
  It matches the full unnumbered location, including spaces. The full JSON
  format keeps the legacy first token for unnumbered locations.
- **Compatibility.** Both trials retain a spaced path with a numeric suffix
  and take verification, fixed date, rename and mute annotations only from
  the trailing metadata. These are deliberate corrections to 3.16.1. Two
  corresponding checks are skipped for the baseline only. Suggestions stay
  separate from confirmed links. A summary can omit evidence and must never
  authorize an action.

On the synthetic 1,000-open ledger, full JSON was 489,259 bytes. The summary
was 689 bytes including `omitted: 995`. Asking for `src/p100.py` returned
184 bytes. Actual token charges and verified fix rates remain unmeasured.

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

| Ledger | Profile | 3.16.1 | Batched Bash | Rust, JSON only |
| --- | --- | ---: | ---: | ---: |
| Empty | fresh | 29.12 / 31.57 | 18.53 / 20.11 | 2.78 / 3.99 |
| Empty | warm | 27.75 / 28.70 | 17.43 / 17.87 | 2.67 / 3.07 |
| 1 open | fresh | 46.83 / 49.48 | 17.53 / 18.45 | 2.81 / 2.94 |
| 1 open | warm | 50.06 / 52.66 | 17.66 / 19.22 | 2.90 / 3.52 |
| 5 mixed | fresh | 139.93 / 188.90 | 24.36 / 30.17 | 3.04 / 3.34 |
| 5 mixed | warm | 138.31 / 164.94 | 25.67 / 28.73 | 3.03 / 3.57 |
| 200 open | fresh | 3966.15 / 4230.21 | 28.41 / 31.08 | 3.03 / 3.50 |
| 200 open | warm | 4031.03 / 4856.94 | 27.80 / 32.18 | 2.88 / 3.51 |
| 1,000 open | fresh | 19892.55 / 22772.40 | 66.35 / 71.09 | 3.63 / 4.39 |
| 1,000 open | warm | 19614.21 / 21359.73 | 67.78 / 73.63 | 3.89 / 4.33 |
| 1,000 mixed | fresh | 23603.02 / 27988.49 | 940.16 / 1201.61 | 4.72 / 5.90 |
| 1,000 mixed | warm | 22330.77 / 27116.15 | 966.42 / 1026.83 | 4.47 / 5.22 |

The JSON-only build (`23f6a9d6683a`, SHA-256 prefix) took about 1/5,043 of
the release time and 1/17.4 of the batched Bash time for the warm 1,000-open
command. Those ratios apply to that command and build alone.

A second run replaced the release control with the installed Rust binary
that also supports summaries (`0902b210f61f`). It repeated all six cases.
Its warm 1,000-open result was **3.97 / 4.78 ms** and warm 1,000 mixed was
**4.16 / 4.53 ms**. The JSON-only control measured 3.91 / 4.77 and
4.01 / 4.42 ms respectively in that run.

| Reader | Uncompressed files measured | Peak RSS, warm 1,000 open |
| --- | ---: | ---: |
| 3.16.1 script and all `lib/*.sh` | 766,139 B | 8,962,048 B |
| Bash script and `lib/parse-entries.sh` | 46,595 B | 10,272,768 B |
| Rust JSON-only binary | 411,152 B | 2,588,672 B |
| Installed Rust binary, second run | 411,296 B | 2,605,056 B |

RSS is the highest per-command `wait4` result in the cell. Concurrent child
process memory is not summed. The 3.16.1 size includes code for other
commands. System tools and shared libraries are excluded throughout.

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

In separate empty Mac profiles, each host installed one skill, zero agents
and zero hooks. All six files matched the source digests. The installed
readers returned identical summaries for the small mixed fixture. Each
passed 100 exact file requests and excluded all 100 lookalikes.

| Host | Observed in the isolated profile |
| --- | --- |
| Claude Code 2.1.353 | Strict directory validation, marketplace install and `plugin details` showed `inbox`. A disposable `--init-only` setup hook ran the installed binary. |
| Codex 0.179.0 | Local marketplace install and `skills/list` showed one enabled `found-issues:fi`. The Codex sandbox ran the installed binary. |
| Antigravity 1.6.1 | Native manifest installed as `found-issues`. Strict validation had zero findings. The binary ran directly from the reported plugin path. |

Claude estimated ~28 always-on tokens for this single skill versus ~751
for the full 3.16.1 package. Their feature sets differ. This measures
discovery overhead only. No live model turn, automatic recall hook, consent
flow or unattended work ran in any of these tests.

The x86-64 Linux build passed with Rust 1.80.1 and ran offline on **emulated**
Ubuntu 24.04 without compiler tools on PATH. Native Linux timings and host
installs still need verification. Keep the released reader selected until
both target systems pass the complete speed, compatibility and installation
checks and a user can ask for a result through each host. Later increments
cover quiet tracking, proof of a fix and separate opt-ins for unattended
jobs and merges, including one confirmation per previously enabled repo.
