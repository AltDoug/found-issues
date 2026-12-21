---
feature: Verify a requested 4.0 patch
sources:
  - v4/src/fix/
  - v4/src/main.rs
  - v4/src/project.rs
  - v4/src/review.rs
  - v4/src/storage.rs
  - v4/skill.md
  - v4/help.md
  - v4/Cargo.toml
proven: 2026-12-21
proven-hash: e0d82d5669eb
proven-sources: 20eedafe7150
---

## What it is

A requested 4.0 fix returns a reviewable patch only when a named failure
becomes a pass with all controls intact. This drives the local preview CLI
with a deterministic edit. It uses no model or unattended 3.x worker.

## Parts

- Choose one eligible issue and recheck the selection against Git.
- Prove the original failure, check the edit and return a diff.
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
$F run "$SB" 'set -e
p="$FI_ROOT/v4/target/release/found-issues"
git add test_first.py
git commit -qm "Exercise empty input"
"$p" log "src/util.py:6 — first([]) raises IndexError instead of returning None"
cp docs/found-issues.md "$SB/original"
ticket=$("$p" review next | jq -er ".ticket | strings")
proof() {
  "$p" fix "$ticket" --case test_first.First.test_empty --expect "empty list raised IndexError" "$@" -- python3 -B -m unittest -v test_first
}
proof >"$SB/before"
jq -e ".status == \"reproduced\" and .attempts == 0 and .before.failed == 1" "$SB/before"
proof --edit "$SB/change.json" >"$SB/after"
jq -e ".status == \"checks_passed\" and .attempts == 1 and .after.total == 2 and .after.failed == 0" "$SB/after"
jq -er ".patch" "$SB/after" >"$SB/review.patch"
git apply --check "$SB/review.patch"
mkdir "$SB/replay"
cp -R src test_first.py "$SB/replay/"
(
  cd "$SB/replay"
  git apply "$SB/review.patch"
  python3 -B -m unittest -v test_first
)
git diff --exit-code HEAD
echo "Patch applies. Source untouched."
echo "# pending work" >>src/util.py
cp src/util.py "$SB/pending"
proof --edit "$SB/change.json" >"$SB/stale"
jq -e ".status == \"blocked\" and .attempts == 0 and .patch == null" "$SB/stale"
cmp src/util.py "$SB/pending"
cmp docs/found-issues.md "$SB/original"
echo "Stale work blocked. Ledger preserved."'
$F rc "$SB" 0
$F has "$SB" 'Patch applies. Source untouched.'
$F has "$SB" 'Stale work blocked. Ledger preserved.'
~~~

## What proves it works

The first check reproduces the error, the proposed patch passes both tests
and Git accepts the diff. A later source change blocks the same ticket.
The original ledger stays byte-identical.

## Gotchas

Tests run as the local user. Only use the trusted fixture here. The sandbox
isolates the profile and mocks paid engines, but cannot judge an agent's
choice of test, edit or explanation. Test those separately with approval.
