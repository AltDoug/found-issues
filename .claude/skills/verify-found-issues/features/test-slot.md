---
feature: One test run at a time, at low priority
also-called: testSlot, niceness, test slot, waiting for the test slot
sources:
  - lib/autofix-slot.sh
  - lib/fix-plumbing.sh
proven: 2026-11-28
proven-hash: f1b697c6afa6
proven-sources: 69281fd1f694
---

## What it is

Every test run found-issues starts takes one slot per user and machine, so runs in different repos do not overlap, and runs under `nice`.

## Parts

| What you see | What it does | Drive it by |
|---|---|---|
| `found-issues: waiting for the test slot, held by ...` | Another run holds the machine's slot | two `fix test` at once |
| `found-issues: got the test slot after 3s` | The wait ended | the same |
| `... running without it` | The wait limit passed | `FOUND_ISSUES_AUTOFIX_SLOT_WAIT_SECS=0` |
| `Test slot: held by ... for 12s` | Who holds it now | `autofix status`, in a GitHub repo |
| The settings | On/off and the niceness | `config autofix.testSlot`, `config autofix.niceness` |

## How to get to it

On by default. Auto-fix takes it by itself; `found-issues fix test <dir>` is the smallest command that does.

## Driving it

```bash
set -eo pipefail
F=.claude/skills/verify-found-issues/scripts/fi-sandbox.sh; export FOUND_ISSUES_AUTOFIX=off
eval "$($F new test-slot)"; trap '$F rm "$SB"' EXIT
$F run "$SB" 'found-issues config autofix.testCommand "echo ni=\$(ps -o ni= -p \$\$ | tr -d \" \"); sleep 4"'
$F run "$SB" 'found-issues fix test "$REPO" >"$EVIDENCE/first.txt" 2>&1 & sleep 1; found-issues fix test "$REPO" 2>&1; wait'
$F has "$SB" 'found-issues: waiting for the test slot, held by test run in repo'
$F has "$SB" 'found-issues: got the test slot after'
$F has "$SB" 'ni=10'
$F has "$SB" 'tests: pass'
$F run "$SB" 'found-issues config autofix.niceness 0'
$F run "$SB" 'found-issues config autofix.testSlot false'
$F run "$SB" 'found-issues fix test "$REPO" 2>&1'
$F has "$SB" 'ni=0'
```

## What proves it works

- The second run says it waits, names the holder, then gets the slot.
- The test command reports niceness 10 (from a shell at 0), and 0 once the setting is 0.

## Gotchas

- The sandbox has its own state folder, so its slot is not the machine's real one.
- Not driven here: a background auto-fix run (paid engine) and Windows with Git Bash.
