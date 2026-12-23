# Validate the preview locally

Run the installation checks yourself on each supported platform. You
need no other testers, account sign-ins or model calls for these checks.
Use trusted builds with independently checked hashes. Keep project data
and individual trial records outside Git. The plugin collects no results.

## Install, upgrade and roll back

Use the [three local archives](README.md#try-a-local-archive) for the
current platform and the three host CLIs on PATH. From a trusted source
checkout containing the 3.16.1 release commit, set `archives` to the
archive directory and `FI_PREVIEW` to the absolute path of the verified
executable used to build them. This also needs Python 3.9+, Bash, Git,
tar, jq and the 3.x prerequisites.

```bash
set -euo pipefail
export FI_PREVIEW="${FI_PREVIEW:?Set FI_PREVIEW to the verified executable}"
legacy="$(mktemp -d)"
git archive 229e9022c04aa5ddf634ace139e5507312a9f7c5 | tar -xf - -C "$legacy"
python3 -B v4/tests/hosts.py all --archive "$archives" --legacy "$legacy"
```

Require six passing checks per platform. Each host gets two separate
temporary profiles and local projects without remotes. The runner compares
each archive with a reconstruction before unpacking it. It removes the
profiles on exit. You can remove the extracted 3.16.1 copy afterward.

- **Fresh install.** Start without a ledger. Record one bug twice, find it
  once in a fresh process and recover the exact evidence after uninstall.
- **Upgrade.** Log a bug with 3.16.1 in a path containing a space. Upgrade,
  confirm the old record survives without duplication, add a second bug,
  roll back and check both records. Write a third bug with 3.16.1 and
  recover all three after uninstall. Preserve the queue marker, Git
  settings and unrelated Codex hook.
- **Both paths.** Check the installed command, replay file events across
  two session IDs, reject an incomplete fix and independently apply and
  test the accepted diff in a copy. Keep the original project unchanged
  except for the intended records.

Stop on any failed or missing check. These exercises verify the plugin
managers and event handlers. They cannot tell whether a host will trust
and deliver events, or how easily a new user can complete setup. Check
those separately and leave unobserved behavior marked unknown.

## Use it on your projects

Run `fi4 upgrade` in the profile that ran 3.x. Compare `fi4` and
`fi4 list --path FILE` with known issues in the existing Markdown. Use
`fi4 review next` to check eligibility. If earlier work overlaps, leave
that queue alone. Use only one version at a time to write to a ledger.
For a rehearsal, use a historical revision in a separate
disposable project with no remote. Never count a rehearsal as a landed fix.
Get explicit approval before any [model call](pilot/README.md). Try
[`fi4 autofix run N --trial`](README.md#one-issue-one-pull-request) before
the first run that opens a pull request.

The [tracking and repair experiments](TRIALS.md#tracking-and-repair-experiments)
tested a structured task and historical examples. Keep those diagnostics
separate from first-time installs and seven-day outcomes. The
[tracking replay](../evals/tracking/README.md) and
[reference checks](../evals/repairs/README.md) run without paid calls.

## Matched tasks

Freeze the case list and expected outcomes before running. Keep the same
model, effort, budgets, allowed tools, initial cache state, test inputs and
project revision for each comparison. Rotate run order. Use independent
profiles. Keep a private record of each setup and reconcile every planned
case with the input file. Score one cohort at a time. An unmatched run
belongs in the diagnostic notes.

- **Tracking.** Compare no plugin, 3.16.1 and the preview on the same task.
  For each host use at least 100 distinct seeded defects and 100 similar
  clean cases. Vary language, size, path spelling and failure type. Do not
  hint at the bug. Check the original task independently. Count one correct
  observation only with the right location and evidence. Count false reports
  and extra copies separately. A missed or aborted case stays in the sample.
- **Repairs.** Decide eligibility first. Compare 3.16.1 and the preview on
  the same unique issues. Include every turn, retry and failure. Test the
  original revision, candidate and landed change independently. A patch file
  alone earns no credit. Only count a verified change on its intended branch
  that still passes the original proof at least seven days after landing.
  Check reversions and reopenings. Record human review time and regressions.
  This exercise gives no permission to publish or merge anything.

## Score a local file

Run `python3 -B v4/tests/beta.py < /path/to/observations.jsonl` from the
source checkout. Python 3.9+ suffices. The scorer only reads standard input
and prints aggregate counts. It ships in none of the plugin archives.

Use one JSON object per line. Optional `install` observations describe a
person's first attempt to install, record and find the exact issue in a
fresh host session. Count abandoned attempts too. The scorer reports the
number who finished unaided within five minutes. There is no recruitment
quota or pass threshold. Never enter automated checks as people.
These **fictional** examples show the shapes.

```jsonl
{"kind":"install","host":"codex","id":"person-1","incidents":0,"seconds":251,"recovered":true,"helped":false}
{"kind":"tracking","host":"agy","id":"bug-1","incidents":0,"matched":true,"seeded":true,"control":true,"stable":{"complete":true,"correct":false,"wrong":0,"duplicates":0},"preview":{"complete":true,"correct":true,"wrong":0,"duplicates":0}}
{"kind":"fix","host":"claude","id":"case-1","incidents":0,"matched":true,"stable":{"result":"failed","turns":[[900,200,310],null],"review_seconds":30,"regressions":0},"preview":{"result":"landed","merged":1767225600,"checked":1767830400,"holds":true,"turns":[[600,100,200]],"review_seconds":40,"regressions":0}}
```

- Use `claude`, `codex` or `agy`. Use opaque IDs (1–64 lowercase letters,
  digits or hyphens). Count lost records, false closures, unapproved actions
  and background model calls as preview incidents. **Any incident blocks
  the affected feature**, even if a numerical target passes. Totals are
  per host. Inspect the affected rows in the private file before proceeding.
- `control` and `complete` mean the original task passed. `matched` attests
  to the frozen setup. The scorer cannot verify it. Precision includes both
  wrong and duplicate reports in the denominator. Require at least 95%
  precision and 90% recall without a decline against stable, and no drop
  in aggregate completion against either baseline. Inspect each lost
  completion even if another task offset it. Look for rows where the
  control or stable task passed and `preview.complete` is false.
- Use `skipped`, `failed`, `cancelled`, `pending`, `unknown`, `reverted` or
  `landed`. Only `landed` carries timestamps in Unix seconds and the follow-up
  verdict. Set both `checked` and `holds` to null until rechecked. A verified
  reversion, reopening or broken proof means `holds: false`. Update the
  same record when evidence arrives.
- Each turn is `[new input including cache writes, cache reads, output]`.
  Use null for a turn with missing usage. Reserve `[]` for a known stop
  before any call (`skipped`, `cancelled` or `failed`). Only metered turns
  contribute to token totals. A null
  metric means insufficient evidence. Unknown usage, unresolved outcomes
  or no durable fixes prevent a savings claim.
- Compare durable fixes per 100 eligible cases, regressions and review time
  before interpreting the goal of 50% fewer new input plus output tokens
  per durable fix. Break down results by setup and host. A good ratio on a
  handful of cases cannot establish general reliability.

Run `cd v4/tests && python3 -B -m unittest test_beta` to check the counters
on synthetic data. See [the development trials](TRIALS.md) for measured
results and limitations.
