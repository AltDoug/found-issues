# Review one proposed fix

For several active projects, use [supervised mode](SUPERVISED.md). It
checks a single source file with operator-supplied tests and skips repeated
work. The instructions below use the full committed tree for one issue.

Use this **source-only experiment** in a small, trusted, disposable
checkout. The [normal plugin](../README.md) already supports an interactive
fix on all three hosts. This separate launcher can finish **one approved
attempt** without another prompt. It never schedules work, applies a
change to your checkout, closes an issue, publishes a PR or merges.
Nothing in a 3.x configuration grants permission here.

## Before spending anything

Use Python 3.9+, Git, the matching [native CLI](../RELEASE.md#try-fi4-locally)
and a trusted Linux x86-64 CLI of the same version outside the project.
Use a local Docker socket and an already downloaded, digest-pinned
Linux/amd64 image with Git, `/usr/bin/python3`, the needed dependencies
and Bats for a Bats suite. It must run as UID 1000 without volumes. The
launcher never pulls an image. Check that the Docker client and server
support `docker image inspect --platform linux/amd64`. Do not use
untrusted projects or images.

Choose a clean branch in a regular SHA-1 Git checkout. Commit the ledger,
source and tests first. Leave 3.x auto-fix off. The snapshot limit is
10,000 regular files and 64 MiB in total. Each selected input must be
UTF-8 and at most 1 MiB. Start at the checkout root. Use a failing case
and at least one passing control from a committed Python unittest or Bats
file. Prefer a separate committed test file for `--guard`. Its tests run
on the proposed change in a fresh copy. Inspect the result count too.

Start this Bash example at the root of the Found Issues source checkout.
Set `linux_cli` to the absolute path of your checked executable and
`image` to the approved local image name and digest. It creates a
temporary project without remotes using the [reader fixture](../tests/examples.py).
The extra test catches a solution that splits on every line separator.

```bash
set -eu
pilot="$PWD/v4/pilot"
demo="$(mktemp -d)"
python3 -IB - "$demo/project" <<'PY'
from pathlib import Path
import sys
sys.path.insert(0, str(Path("v4/tests").resolve()))
from examples import seed
seed(Path(sys.argv[1]), "fix")
PY
cd "$demo/project"
cat > test_hidden.py <<'PY'
import unittest
from reader import rows

class Extra(unittest.TestCase):
    def test_only_lf(self):
        self.assertEqual(rows("A\rB\nC"), ["A\rB", "C"])
PY
git init -q -b demo
git add reader.py display.py baseline.py test_rows.py test_hidden.py docs/found-issues.md
git -c user.name=Example -c user.email=test@example.org commit -qm example
request=(python3 -IB "$pilot" next --native "$HOME/.local/bin/fi4" --linux "$linux_cli"
  --image "$image" --provider codex --model gpt-6.2-sol
  --test test_rows.py --guard test_hidden.py
  --case test_rows.Rows.test_keep_unterminated_row
  --expect "['A', 'B'] != ['A', 'B', 'C']")
"${request[@]}"
```

Use a ledger line number in place of `next` to select one issue. For
Claude Code, substitute `--provider claude --model sonnet`. Both use
medium effort. Select a model supported by your signed-in subscription.
Use the default profile without home overrides. For Gemini, use the
interactive `/found-issues` command in Antigravity. We have not verified
one-turn operation with host hooks disabled there.

## Review the plan

The first command checks the signed-in account and local Docker image.
It can contact the provider for account information. It neither asks a
model to propose a patch nor runs project tests. Read the entire plan,
including `prompt`, model, paths, expiration and `stop_file`. Treat it as
private. A proposal shares the issue, up to 16,000 bytes of the source
file, the selected test file, case and expected error with that provider.
Test output stays local. The prompt limit is 32 KiB. The guard file is
omitted. Stop if any of that data should stay local.

**One invocation is the entire budget.** The pilot removes the host's own
instructions, skills and tools from the request. Providers can still
charge overages and use internal retries. The cap does not guarantee a
fixed token count or dollar amount. No automatic fallback or second proposal
is allowed. To proceed, personally copy the plan's `approval` value
into `approval` below and rerun this exact request within 15 minutes.

```bash
read -r approval
"${request[@]}" --approve-one-call "$approval"
```

The approval binds the checkout, revision, branch, issue, checks, model,
account, tools, image and prompt. The launcher reserves one attempt and
reproduces the failure before asking for an edit. It refuses a Python
file shadowed by a package. The ordered case names must match across
the first reproduction, the second reproduction and the proposed fix.
Look for the same `cases_id` in the before and after results. An older
runner without this evidence cannot trigger a model call.

The launcher can consume the reservation even when a test blocks the
call. Linked worktrees share the
reservation for the same file contents, line and symptom. A new clone,
new state directory or changed source can start a different attempt.
The limit applies only to this local reservation.

## Stop and inspect

Press Ctrl+C or create the file named by `stop_file` to stop the pilot.
The file also blocks future plans until you remove it. A request already
sent can still count. The host invocation times out after 180 seconds.
Each proof uses a fresh local container with networking disabled, a
read-only root, resource limits and no host mounts. It receives the
committed tree, including files marked `export-ignore`, over standard
input. No Git history is needed. Test code can still read other files
in that snapshot. These checks assume honest tests and trusted tools.

Look in `~/.local/state/found-issues/pilot/<id>/result.json`. A
`review` result names a local `review.patch`. Read it, check the
revision, apply it only by choice, and run the wider project suite.
The ledger stays open. A blocked, interrupted or incomplete result has
no approval to proceed. Keep the receipt and inspect the failure manually.
Never replay an approval after a crash. A reserved call can have unknown
usage. The `usage` array counts new input including cache writes, cached
reads, and output. A null value is unknown.

The [pilot tests](../tests/test_pilot.py) and
[host tests](../tests/test_pilot_hosts.py) exercise these rules without
calling a live model. The [session tests](../tests/test_pilot_session.py)
use stand-in hosts.
