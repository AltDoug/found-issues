# Private beta checklist

Keep the preview in a separate profile and a disposable project. Use builds
with independently checked hashes. Get consent for any model use. Use no
remotes or live automation in the onboarding exercise. No plugin collects
these observations. Keep individual records outside Git.

The [tracking and repair experiments](TRIALS.md#tracking-and-repair-experiments)
tested a structured task and historical examples. Keep those diagnostics
separate from first-time installs and seven-day outcomes. The
[tracking replay](../evals/tracking/README.md) and
[reference checks](../evals/repairs/README.md) run without paid calls.

## First five minutes

Give each newcomer only the right archive, the verified checksum and
this task. Start the timer when they have the files.

> Install the preview in your test profile. Record a reproducible issue.
> Open a fresh session in the same project. Find the location and explain
> what happened. Then remove the preview without losing the issue.

Observe silently. Stop on an unexpected write, permission request the tester
doesn't understand, or a possible charge outside the agreed test. Count one
first attempt per person, including abandoned attempts. Score retrieval only
after a fresh host session identifies the correct location and evidence.
Set `recovered` only for that success. Note any removal failure in the
private trial log. Keep the beta small until at least 10 newcomers across
all three hosts have tried it and 90% succeed unaided within 300 seconds.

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

Use one JSON object per line. These **fictional** examples show the shapes.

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
