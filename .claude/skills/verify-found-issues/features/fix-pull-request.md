---
feature: Fix one issue and open a pull request (4.0)
also-called: autofix on, autofix run, --trial, pull request for one issue
sources:
  - v4/src/auto/
  - v4/src/fix/
  - v4/src/main.rs
  - v4/src/project.rs
  - v4/src/review.rs
  - v4/src/upgrade.rs
  - v4/skill.md
  - v4/help.md
  - v4/tests/stand_ins.py
proven: 2026-12-22
proven-hash: 9a65429bbd08
proven-sources: c57e2f36a35f
---

## What it is

`autofix run N` in the 4.0 program takes one open issue from the report to a
pull request. One model writes the tests and later tries to break the change.
Another edits the cited file. It needs an agreement per clone and never merges.
This drive uses stand-in models, a stand-in GitHub CLI and a local remote.

## Parts

| Control | Purpose | Drive it by |
|---|---|---|
| Terms | Nothing runs before a clear yes | `autofix on`, then `--agree` |
| Trial | Everything except the branch and the pull request | `autofix run 3 --trial` |
| Pull request | One commit with the fix, its tests and the closed entry | `autofix run 3` |
| Open objection | A proven gap keeps the change on this computer | an edit that breaks a blank row |
| Off | Stops new runs | `autofix off` |

## How to get to it

Build from source with Rust 1.89+. Python 3.9+ runs the tests of the scratch
project. macOS has the sandbox built in. Linux needs a working `bwrap`.

## Driving it

~~~bash
set -eo pipefail
export FOUND_ISSUES_AUTOFIX=off CARGO_TARGET_DIR="$PWD/v4/target"
bash v4/build.bash
F=.claude/skills/verify-found-issues/scripts/fi-sandbox.sh
eval "$($F new fix-pr)"
trap '$F rm "$SB"' EXIT
$F doctor "$SB"
python3 -B - "$SB" <<'PY'
import json
from pathlib import Path
import sys
sys.path.insert(0, "v4/tests")
import stand_ins
sb = Path(sys.argv[1])
stand_ins.install(sb / "tools")

def case(name, kind, call, want):
    return dict(name=name, kind=kind, place="First",
                code=f"def {name}(self):\n    self.assertEqual(first({call}), {want})")

written = dict(question="", cases=[
    case("test_empty_list", "reported", "[]", None), case("test_empty_tuple", "related", "()", None),
    case("test_one", "keeps", "[7]", 7)])
def edit(new):
    return dict(edits=[dict(old="    return items[0]\n", new=f"    return {new}\n")])
good = edit("items[0] if items else None")
wrong = edit("(items[0] or None) if items else None")
accept = dict(verdict="accept", input="", why="", name="", code="", place="")
zero = dict(verdict="reject", input="A list that starts with 0", why="It returns None.",
            **{k: v for k, v in case("test_zero", "", "[0, 2]", 0).items() if k != "kind"})
answers = dict(checkout=str(sb / "repo"), tests=[written] * 3,
               fix=[good, wrong, wrong, good], review=[accept, zero, zero, accept])
(sb / "tools/answers.json").write_text(json.dumps(answers))
(sb / "repo/test_util.py").write_text(
    "import unittest\nfrom src.util import first\n\n\nclass First(unittest.TestCase):\n"
    "    def test_two(self):\n        self.assertEqual(first([1, 2]), 1)\n")
PY
$F run "$SB" 'set -e
unset FOUND_ISSUES_AUTOFIX
export PATH="$SB/tools:$PATH"
p="$FI_ROOT/v4/target/release/found-issues"
url=https://github.com/example/project.git
git init -q --bare -b main "$SB/remote.git"
git config --global "url.$SB/remote.git.insteadOf" "$url"
git remote add origin "$url"
"$p" log "src/util.py:6 — first([]) raises IndexError instead of returning None"
git add . && git commit -qm "Report an empty list" && git push -q origin main
git fetch -q && git remote set-head origin main
line=$(grep -n "first(\[\])" docs/found-issues.md | cut -d: -f1)
status() { jq -r ".status, .reason // empty"; }

"$p" autofix run "$line" | status
test ! -e "$SB/tools/codex.jsonl"
"$p" autofix on
"$p" autofix on --daily 4 --agree | tail -1
"$p" doctor | grep -F "Nothing merges on its own"

"$p" autofix run "$line" --trial | tee "$SB/trial" | status
test "$(git ls-remote --heads origin | wc -l | tr -d " ")" = 1
git apply --check "$(jq -er .patch_file "$SB/trial")"
echo "Trial kept everything local."

"$p" autofix run "$line" | tee "$SB/gap" | status
test "$(git ls-remote --heads origin | wc -l | tr -d " ")" = 1
echo "A proven gap opened nothing."

"$p" autofix run "$line" | tee "$SB/done" | status
branch=$(jq -er .branch "$SB/done")
git fetch -q origin "$branch"
git diff --stat main FETCH_HEAD
git show FETCH_HEAD:docs/found-issues.md
git worktree add -q "$SB/landed" FETCH_HEAD
(cd "$SB/landed" && python3 -B -m unittest -v test_util)
jq -r . "$SB/tools/body.jsonl"
test -z "$(git status --porcelain)" && test "$(git branch --show-current)" = main
echo "Checkout untouched."

"$p" autofix run "$line" | status
"$p" autofix off
"$p" autofix run "$line" | status'
$F rc "$SB" 0
$F has "$SB" 'Nothing is on yet. If the user agrees, repeat the command with --agree.'
$F has "$SB" 'Trial kept everything local.'
$F has "$SB" 'needs_review'
$F has "$SB" 'A list that starts with 0 It returns None.'
$F has "$SB" 'A proven gap opened nothing.'
$F has "$SB" '(verified: ai) (fixed: '
$F has "$SB" 'Checkout untouched.'
$F has "$SB" 'This issue already has a pull request: https://github.com/example/project/pull/7'
$F count "$SB" 2 'Automatic fixes are off in this clone. Ask the user first'
~~~

## What proves it works

The first run is refused and no model starts. After the agreement a trial
returns a patch and leaves the remote alone. An edit that turns 0 into None
passes the new tests, but the second model's own test fails, so nothing is
pushed. The right edit opens one pull request. Its branch holds the fix, its
tests and the entry marked fixed, and its tests pass in a fresh checkout. The
working checkout stays clean. A repeat names the earlier pull request.

## Gotchas

- The sandbox forces `FOUND_ISSUES_AUTOFIX=off`. This drive lifts it only after
  the stand-ins come first on PATH. Never lift it anywhere else.
- Real models are measured separately with `evals/mined/whole.py`. That spends
  your subscription, so agree on it first.
- Your own Codex or Claude Code sandbox can refuse a nested one. Run it outside.
