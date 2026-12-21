# Contributing to found-issues

Thanks for considering a contribution. The project is small enough that
most things can ship quickly if they fit the design.

## Quick start

1. **Fork** the repo and clone locally
2. **Branch** off `main`: `git checkout -b your-branch-name`
3. **Make changes** — see "What kinds of contributions are welcome" below
4. **Run tests**: `bats --jobs 8 tests/` (install via `brew install bats-core parallel` if needed; plain `bats tests/` runs the same suite serially, about 10x slower)
5. **Open a PR** against `main` with a description of the change

## What kinds of contributions are welcome

**Bug fixes** — always welcome. Open a PR directly with a test reproducing the bug.

**Small features** — additions that fit the existing design. Examples
that would land quickly:

- New regex pattern in `lib/parse-entries.sh` for a new annotation form
- New error message in a hook
- Documentation improvements
- New tests for existing behavior
- Bash portability fixes

**Larger features** — please open an issue first. Examples:

- New slash commands
- New hook events
- New modes beyond the existing four
- Format spec extensions
- Per-repo configuration files

We'll discuss the design before you spend time implementing. Saves
everyone effort.

## What's NOT in scope

These have been considered and explicitly rejected:

- **Web UI / dashboard** — the file is the interface
- **Central server / cloud sync** — issues live in git, that's the point
- **Issue assignment / ownership / milestones** — use a real tracker for that
- **Auto-priority sorting beyond `[!]`** — order is observation order
- **Host-specific ledger formats** — Claude Code and Codex share one Markdown
  ledger. Keep host-specific setup and event handling separate from the format.

## Project structure

```
.claude-plugin/    Claude Code plugin manifest
.codex-plugin/     Codex plugin manifest
bin/               CLI binary
codex-skills/      Codex skills
commands/          Slash command markdown files
docs/              User-facing documentation
evals/reader/      Read-only 4.0 CLI comparison and fixtures
hooks/             Hook scripts + hooks.json registration
lib/               Shared bash libraries (sourced by CLI + hooks)
skills/            Agent rules (SessionStart injects the body)
tests/             bats-core test suite
```

## Coding conventions

**Bash**:

- `set -euo pipefail` at the top of every script
- Functions prefixed `fi_` to namespace
- Compatible with bash 3.2+ where reasonable; bash 5+ allowed for plugin
  hooks since Claude Code provides bash 5+
- Pure functions in `lib/`; side effects in `bin/`/`hooks/`
- Use `[[ "$x" =~ $pattern ]]` with `pattern` assigned to a variable
  (bash 5.3 chokes on inline patterns with `\)`)
- Cross-platform: BSD vs GNU sed/date/stat — test both branches in CI

**Markdown** (commands/skills/docs):

- Frontmatter required for slash commands and skills (see existing
  examples)
- Em-dash `—` (U+2014) for separators in entries; never hyphen
- ISO 8601 dates only

**JSON** (manifests, hooks.json):

- 2-space indent
- Validates via `jq empty` (CI checks this)

## Testing

The bats test suite is the primary safety net:

```bash
bats --count tests/            # show the exact number of Bats tests
bats --jobs 8 tests/           # run all, 8 at a time (needs GNU parallel)
bats tests/                    # run all, one at a time
bats tests/canonicalize.bats   # run one file
```

Tests run side by side under `--jobs`, so a test keeps its state in its own
temp dirs (`fi_setup_tmp`, `$BATS_TEST_TMPDIR`) and never kills processes by a
pattern another test could also match.

To see a change work for real (the CLI, a hook or a statusline shim in a
throwaway sandbox, never your own ledger), follow
[`.claude/skills/verify-found-issues/SKILL.md`](.claude/skills/verify-found-issues/SKILL.md).

When adding code, add tests. Existing files in `tests/` are good
reference — they cover lib functions, CLI subcommands, and hooks.

For changes to the [4.0 reader trial](evals/reader/README.md), run
`bash evals/reader/check.bash`. It checks complete JSON output and file
recall against synthetic issues. The build can download locked dependencies.
The checks use temporary projects and make no model calls.

The [test workflow](.github/workflows/test.yml) runs the Bats suite on
Ubuntu for code PRs and on Ubuntu and macOS after merge. Some documentation
changes skip Bats. Wait for all required checks before merging.

## Commit messages

We follow Conventional Commits loosely:

- `feat: ...` — new feature
- `fix: ...` — bug fix
- `docs: ...` — documentation only
- `test: ...` — test changes only
- `chore: ...` — repo housekeeping (CI, deps, etc.)
- `refactor: ...` — code change without behavior change

The body should explain *why*. The diff explains *what*.

## PR conventions

- One topic per PR — easier to review, easier to revert
- Include a "Test plan" section in the PR body (existing PRs are
  reference)
- Don't squash-merge yourself; the maintainer will squash on merge
- Keep PRs focused; resist scope creep

## Security

If you find a security issue, please **don't** open a public issue.
Email the maintainer directly (find via [AltDoug's GitHub profile](https://github.com/AltDoug))
and we'll coordinate disclosure.

## License

By contributing, you agree your contributions are licensed under the
project's MIT License. See [LICENSE](LICENSE).

## Code of conduct

Be kind. Critique code, not people. Assume good intent. Disagree
explicitly and concretely if you must. Anyone behaving badly will be
removed without further discussion.
