# Found Issues features

Every feature that a user has, one file each. Find it by the command or the message on
screen, open the file, follow **Driving it**. `proven:` in the file says when it last worked.
Each block works pasted alone from the repository root. The usual way to run them is the kit
checker's `--run` (see Features in `../SKILL.md`).

| Feature | Also called |
|---|---|
| [Record, close and merge](list.md) | log, list, show, close, reopen, later, ask, answer, merge, start text |
| [Fix an issue](fix.md) | fix start, fix ship, Auto-fix, Auto-merge, fix agent, check agent |
| [Coming from version 3](upgrade.md) | upgrade, status, counter, status line, old commands |

## Shared code

- `src/` the program that every feature goes through
- `reader/` reads the list for every command
- `Cargo.toml`, `Cargo.lock` version and dependencies
- `package.py`, `launcher.sh` the plugin around the program, for every host
- `help.md` the one page for users

## Not features

- `.github/` CI and the release
- `publish.bash` puts a release into the branch `plugin`
- `build.bash`, `check.bash` build and test
- `examples/` the stand-in for GitHub
- `tests/`, `evals/` tests and rebuilt bugs
- `docs/`, `assets/` documents and pictures
- `LICENSE`, `THIRD-PARTY.md` licences
- `.gitattributes`
