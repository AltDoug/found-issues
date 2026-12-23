# Contribute

Thank you for helping. Bug fixes with a test are always welcome. For something new, please
open an issue first, so that we can talk about it before you spend time on it.

## Start

You need Rust 1.89 or newer, Git and Python 3.9 or newer.

```bash
bash check.bash
```

This checks the format, builds the program and runs all tests in about a minute. It installs
nothing and starts no model. To try your change in a real session, make a plugin in a new
folder and start Claude Code with it:

```bash
python3 package.py target/release/found-issues /tmp/found-issues-try
claude --plugin-dir /tmp/found-issues-try/plugins/found-issues
```

[How it is built](docs/how-it-is-built.md) says what each file does and why. The
[design](docs/superpowers/specs/2026-12-22-found-issues-4-design.md) has the measurements
behind it.

## What fits

- **The program does what must be exact, the agent does the rest.** It runs no model, no test
  and no code of the project.
- **Quiet by default.** A hook starts only when it has a job, answers in milliseconds and
  never stops the user.
- **The same everywhere.** Mac, Windows and Linux. One list format for all agents.
- **Texts are part of the product.** Plain words, short sentences. The user may not be a
  developer.

What we don't plan: a web page, a server, owners, milestones or priorities beyond “critical”.

## A pull request

- One topic, with a test that fails without your change.
- Say why in the description. The diff says what.
- Texts for the agents (`agents/`, `skills/`, `src/brief.rs`) change what models do. Say how
  you tried them. [`evals/mined`](evals/mined) has rebuilt bugs for that.
- GitHub runs the tests on Mac, Windows and Linux. The maintainer merges.

A new version number in `Cargo.toml` with its part in `CHANGELOG.md` is a release: after the
merge, GitHub builds the plugin and gives it to everybody.

Found a security hole? Don't open an issue, see [SECURITY.md](SECURITY.md).

By contributing you agree to the [MIT license](LICENSE). Be kind, and argue about code and not
about people.
