---
feature: Supervised 4.0 auto-fixer
also-called: supervised scan, status, stop, resume
sources:
  - v4/pilot/
proven: 2026-12-22
proven-hash: 61151c18ef8d
proven-sources: 044d52d5cde2
---

## What it is

The supervised pilot checks projects for open issues with a matching local test.
Scanning and pausing work without a provider, a Docker image or a subscription.
No match authorizes a request.

## Parts

| Control | Purpose | Drive it by |
|---|---|---|
| Scan | Find a covered issue, then detect source drift | `supervised scan --file` |
| Pause | Block new work | `supervised stop` |
| Usage | See pause state, attempts, calls and signed-off patches | `supervised status` |
| Reviewer | A second model tries to break each verified edit | `supervised run --reviewer`, paid |
| Continue | Clear the pilot's own stop file | `supervised resume` |

## How to get to it

Run from the repository root with Python 3.9+, the normal sandbox prerequisites
and the locked Rust build dependencies. Use only the private sandbox below.

## Driving it

~~~bash
set -eo pipefail
export FOUND_ISSUES_AUTOFIX=off CARGO_TARGET_DIR="$PWD/v4/target"
bash v4/build.bash
F=.claude/skills/verify-found-issues/scripts/fi-sandbox.sh
eval "$($F new supervised)"
trap '$F rm "$SB"' EXIT
$F doctor "$SB"
mkdir -m 700 "$SB/checks"
cat >"$SB/checks/visible.py" <<'PY'
import unittest
from src.util import first

class First(unittest.TestCase):
    def test_empty(self):
        try:
            self.assertIsNone(first([]))
        except IndexError:
            self.fail("empty list raised IndexError")
    def test_zero(self):
        self.assertEqual(0, first([0]))
PY
cat >"$SB/checks/guard.py" <<'PY'
import unittest
from src.util import first

class Guard(unittest.TestCase):
    def test_tuple(self):
        self.assertIsNone(first(()))
PY
jq -n --arg root "$SB/repo" '{projects:[{root:$root,checks:[{
  source:"src/util.py",line:6,test:"visible.py",guard:"guard.py",
  case:"visible.First.test_empty",expect:"empty list raised IndexError"
}]}]}' >"$SB/checks/checks.json"
$F run "$SB" 'set -eo pipefail
p="$FI_ROOT/v4/target/release/found-issues"
pilot() { python3 -IB "$FI_ROOT/v4/pilot" supervised "$@"; }
scan() { pilot scan --native "$p" --file "$SB/checks/checks.json"; }
"$p" log "src/util.py:6 — first([]) raises IndexError"
cp docs/found-issues.md "$SB/before"
scan | jq -e ".ready == 1 and .calls == 0 and .projects[0].checks[0].ready"
pilot stop | jq -e ".paused"
if scan >"$SB/blocked"; then exit 1; fi
grep -F "stopped by request" "$SB/blocked"
pilot status | jq -e ".paused and .attempts == 0 and .remaining_fixes == 0"
pilot resume | jq -e ".paused == false"
scan | jq -e ".ready == 1"
git diff --exit-code -- src/util.py
echo "# uncommitted" >>src/util.py
scan | jq -e ".ready == 0 and .projects[0].checks[0].reason != null"
pilot status | jq -e ".attempts == 0 and .calls == 0 and .signed_off == 0 and .busy == false"
pilot run --help | grep -F -- "--reviewer"
cmp "$SB/before" docs/found-issues.md'
$F snap "$SB" after
$F rc "$SB" 0
~~~

## What proves it works

The block checks a ready count of one, refusal during a pause, recovery
after resume, refusal after a source edit, an unchanged ledger, and zero
attempts or calls. Inspect the transcript and the final sandbox snapshot.

## Gotchas

Not driven: the container probe, provider approval, proposal, the second
model's review, export and later outcomes require separate checks. The offline tests in
`v4/tests/test_supervised.py` use stand-ins for Docker and the provider.
Corrections and host sessions have stand-ins in `v4/tests/test_pilot_session.py`.
An agent session can export `GIT_*` variables. Any beyond the few harmless
ones makes every project unreadable, and `reason` in the scan says so.
Never run the paid workflow from this kit.
