# Found Issues 4.0 development preview

This is an opt-in developer build for disposable checkouts. The marketplace
plugin, its settings and the [3.x CLI](../bin/found-issues) remain unchanged.
There is no 4.0 release or automatic upgrade.

## Try one issue

On macOS or Linux, use Rust 1.89+ with Cargo, rustfmt and Clippy, Python
3.9+ and Git. The initial build can download the locked dependencies. From
the repository root, run the following in a fresh shell.

```sh
set -eu
bash v4/check.bash
fi_bin="${CARGO_TARGET_DIR:-$PWD/v4/target}/release/found-issues"
fi_bin="$(cd "$(dirname "$fi_bin")" && pwd -P)/found-issues"
demo="$(mktemp -d)"
(
  cd "$demo"
  git init -q
  printf '%s\n' 'def rows(s):' '    return s.split("\n")[:-1]' > reader.py
  git add reader.py
  git -c user.name=Example -c user.email=test@example.org commit -qm example
  "$fi_bin" doctor
  python3 -B -c 'from reader import rows; print(rows("A\nB\nC"))'
  "$fi_bin" log 'reader.py:2 — expected three rows without a final LF, read two'
  "$fi_bin" list --path reader.py
  "$fi_bin" review 3
)
```

The first record is on ledger line 3. Running the same log twice adds one
record. Review shows the committed revision and evidence for one candidate.
It never grants permission. Changing the source or staging a change blocks
the candidate. Keep the disposable directory for inspection or remove it
once done.

## What runs

- **Local commands** share the [Rust reader](../evals/reader/README.md).
  A plain directory can read its own ledger. In a Git checkout the nearest
  ledger wins up to the worktree boundary. Source paths are relative to that
  ledger's project. New ledgers go in `docs/found-issues.md`.
- **Recording** checks Git policy, path and line, then locks and appends.
  Exact duplicate open or deferred observations stay put. A different symptom
  at the same location stays distinct. Conflicts and unknown statuses block
  writes. Keep 3.x and manual writers out of the test checkout. The lock
  coordinates cooperating 4.x processes only.
- **Lookup** shows five open issues with actionable items first. Use
  `list --summary --path FILE` or `--page N` for more. Full JSON is for scripts.
  Unknown statuses are counted as warnings in summaries and omitted from
  full JSON. The preview accepts ledgers up to 32 MiB and UTF-8 source
  files up to 8 MiB. It refuses linked ledgers, common credential files and
  binary evidence. It cannot determine whether a description is safe to share.
- **Recall** sends a short rule at startup. On supported file events, hooks
  send counts only. Passive lookup skips ledgers over 4 MiB. Use the CLI
  for larger ledgers. A bounded cache under `$XDG_CACHE_HOME/found-issues/v4`
  (normally `~/.cache/found-issues/v4`) stores hashes and counts, never paths
  or descriptions. Slots can be reused. Cache loss or contention can skip
  or repeat a reminder. Explicit lookup works without any hook.
- **A requested patch** stays in the current session and an isolated copy.
  [The skill](skill.md) calls for an agreed baseline, reproduction, one patch
  and unchanged checks. The preflight checks eligibility. The human still
  reviews the proof. There is no automatic test execution, retry, closure,
  provider switch, publishing or merging.

## Local plugin checks

The optional [host test](tests/hosts.py) uses real local plugin managers
with temporary homes, a linked Git worktree, no remote and no model prompt.
Run only for installed clients. It also checks removal. For a round trip
append `--legacy PATH` pointing to a **trusted** extracted 3.16.1 runtime.
On Codex that variant runs the old hook installer and cleanup in the scratch
profile and checks that another hook survives. It requires the 3.x tools.

```sh
python3 -B v4/tests/hosts.py claude
python3 -B v4/tests/hosts.py codex
python3 -B v4/tests/hosts.py agy
```

Set `FI_PREVIEW` to the absolute executable path for a custom target directory.
To inspect a bundle, build with `bash v4/build.bash`, then run
`python3 -B v4/package.py HOST BINARY EXPECTED_SHA256 NEW_DIRECTORY`. Use
the digest from the trusted build. A local checksum identifies bytes. It
does not establish the publisher's identity. The executable must match the
target platform. No download or global settings edit occurs during staging.

| Host | Skill name in the bundle | Hooks to check |
| --- | --- | --- |
| Claude Code | `inbox` | Session start and successful file tools |
| Codex | `fi` | Session start and successful patches, subject to trust in `/hooks` |
| Gemini through Antigravity CLI | `found-issues` | Session start, file tools and the next invocation |

See [the installed help](help.md) and [test evidence](TRIALS.md). Do not
replace an active 3.x profile. Legacy Codex user hooks can outlive the
version they point to. Check with `doctor --codex`. Existing workers and
already armed merges can continue outside this preview. A 3.x rollback can
restore those permissions. A public switch needs migration, recovery,
separate repo and merge consent, and release packaging checks first.
