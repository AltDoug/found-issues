---
feature: Verify a requested 4.0 patch
sources:
  - v4/reader/src/parse.rs
  - v4/reader/src/summary.rs
  - v4/src/fix/
  - v4/src/main.rs
  - v4/src/project.rs
  - v4/src/review.rs
  - v4/src/storage.rs
  - v4/skill.md
  - v4/help.md
  - v4/Cargo.toml
proven: 2026-12-22
proven-hash: 25643e946e87
proven-sources: 6feb53c06325
---

## What it is

A requested 4.0 fix returns a reviewable patch only when a named failure
becomes a pass with all controls intact. This drives the local preview CLI
with a deterministic edit. It uses no model or unattended 3.x worker.

## Parts

- Choose one eligible issue and recheck the selection against Git.
- Prove the original failure, check the edit and return a diff.
- Withhold a tempting fix that fails a separate approved test.
- Verify a new test separately and reject an edit if the test changes.
- Block stale work without changing source or closing the issue.

## How to get to it

Use the bundled preview binary from a trusted Git project. To drive from
source, use the normal Cargo target directory with Rust 1.89+, Python 3.9+
and the sandbox prerequisites. The initial build needs the locked crates.

## Driving it

~~~bash
set -eo pipefail
export FOUND_ISSUES_AUTOFIX=off CARGO_TARGET_DIR="$PWD/v4/target"
bash v4/build.bash
F=.claude/skills/verify-found-issues/scripts/fi-sandbox.sh
eval "$($F new preview-proof)"
trap '$F rm "$SB"' EXIT
$F doctor "$SB"
cat >"$SB/repo/test_first.py" <<'PY'
import unittest
from src.util import first

class First(unittest.TestCase):
    def test_empty(self):
        try:
            self.assertIsNone(first([]))
        except IndexError:
            self.fail("empty list raised IndexError")

    def test_falsy(self):
        self.assertEqual(first([0, 2]), 0)
PY
cat >"$SB/change.json" <<'JSON'
{"old":"return items[0]","new":"return items[0] if items else None"}
JSON
cat >"$SB/extra.py" <<'PY'
import unittest
from src.util import first

class Extra(unittest.TestCase):
    def test_empty_tuple(self):
        try:
            self.assertIsNone(first(()))
        except IndexError:
            self.fail("empty tuple raised IndexError")
PY
cp "$SB/extra.py" "$SB/repo/test_extra.py"
cat >"$SB/incomplete.json" <<'JSON'
{"old":"return items[0]","new":"return None if items == [] else items[0]"}
JSON
$F run "$SB" 'set -e
p="$FI_ROOT/v4/target/release/found-issues"
git add test_first.py test_extra.py
git commit -qm "Exercise empty input"
found-issues log "src/util.py:first — legacy label on first"
"$p" list | grep -F "src/util.py:first — legacy label on first"
"$p" list --summary | jq -e ".items[0] | .label == \"src/util.py:first\" and .path == null"
"$p" list --summary --path src/util.py | jq -e ".open == 0"
"$p" review next | jq -e ".status == \"blocked\" and .ticket == null"
echo "Legacy label visible. No repair ticket."
"$p" log "src/util.py:6 — first([]) raises IndexError instead of returning None"
cp docs/found-issues.md "$SB/original"
ticket=$("$p" review next | jq -er ".ticket | strings")
proof() {
  "$p" fix "$ticket" --case test_first.First.test_empty --expect "empty list raised IndexError" "$@" -- python3 -B -m unittest -v test_first
}
proof --guard test_extra.py >"$SB/before"
jq -e ".status == \"reproduced\" and .attempts == 0 and .before.failed == 1" "$SB/before"
proof --guard test_extra.py --edit "$SB/incomplete.json" >"$SB/incomplete"
jq -e ".status == \"blocked\" and .after.total == 2 and .after.failed == 0 and .patch == null and
  .reason == \"The independent guard did not pass in full.\"" "$SB/incomplete"
proof --guard test_extra.py --edit "$SB/change.json" >"$SB/after"
jq -e ".guard.total == 1 and .guard.failed == 0" "$SB/after"
jq -es ".[0].before.cases_id as \$id | (\$id | type) == \"string\" and
  .[1].before.cases_id == \$id and .[1].after.cases_id == \$id" "$SB/before" "$SB/after"
echo "Independent guard blocked an incomplete patch."
jq -e ".status == \"checks_passed\" and .attempts == 1 and .after.total == 2 and .after.failed == 0" "$SB/after"
jq -er ".patch" "$SB/after" >"$SB/review.patch"
git apply --check "$SB/review.patch"
mkdir "$SB/replay"
cp -R src test_first.py test_extra.py "$SB/replay/"
(
  cd "$SB/replay"
  git apply "$SB/review.patch"
  python3 -B -m unittest -v test_first test_extra
)
git diff --exit-code HEAD
echo "Patch applies. Source untouched."
extra() {
  "$p" fix "$ticket" --regression "$SB/extra.py" --case test_fi_regression.Extra.test_empty_tuple \
    --expect "empty tuple raised IndexError" "$@" -- python3 -B -m unittest -v test_first.First.test_falsy
}
extra >"$SB/probe"
key=$(jq -er "select(.status == \"reproduced\" and .before.failed == 1) | .proof | strings" "$SB/probe")
jq --arg key "$key" ".proof = \$key" "$SB/change.json" >"$SB/bound.json"
extra --edit "$SB/bound.json" >"$SB/verified"
jq -e ".status == \"checks_passed\" and .after.total == 2 and .after.failed == 0" "$SB/verified"
jq -er ".patch" "$SB/verified" | cmp - "$SB/review.patch"
cp "$SB/extra.py" "$SB/replay/test_fi_regression.py"
(cd "$SB/replay" && python3 -B -m unittest -v test_first test_fi_regression)
echo "# changed" >>"$SB/extra.py"
extra --edit "$SB/bound.json" >"$SB/switched"
jq -e ".status == \"blocked\" and .attempts == 0 and .patch == null" "$SB/switched"
test ! -e test_fi_regression.py
git diff --exit-code HEAD
echo "Separate test passed. Changed test blocked."
echo "# pending work" >>src/util.py
cp src/util.py "$SB/pending"
proof --edit "$SB/change.json" >"$SB/stale"
jq -e ".status == \"blocked\" and .attempts == 0 and .patch == null" "$SB/stale"
cmp src/util.py "$SB/pending"
cmp docs/found-issues.md "$SB/original"
echo "Stale work blocked. Ledger preserved."'
$F rc "$SB" 0
$F has "$SB" 'Legacy label visible. No repair ticket.'
$F has "$SB" 'Independent guard blocked an incomplete patch.'
$F has "$SB" 'Patch applies. Source untouched.'
$F has "$SB" 'Separate test passed. Changed test blocked.'
$F has "$SB" 'Stale work blocked. Ledger preserved.'
~~~

## What proves it works

A 3.x label stays visible without selecting a local file or authorizing a fix.
The first check reproduces the error. An edit that handles only lists passes
both visible checks but fails on an empty tuple. The corrected patch passes
all three tests and Git accepts it. A second proof with an external test returns the
same patch. Changing that test blocks the edit. A later source change blocks
the original ticket. The ledger stays byte-identical.

## Gotchas

Tests run as the local user. Only use the trusted fixture here. The sandbox
isolates the profile and mocks paid engines, but cannot judge an agent's
choice of test, edit or explanation. Test those separately with approval.
