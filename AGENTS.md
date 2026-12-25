# For agents that install or change Found Issues

## Install it for a user

You need Git. For pull requests the user also needs `gh`, signed in. There is nothing to
build, copy or edit, and no setup step.

**Claude Code**

```bash
claude plugin marketplace add AltDoug/claude-plugins
claude plugin install found-issues@altdoug-plugins
```

**Codex**

```bash
codex plugin marketplace add AltDoug/claude-plugins
codex plugin add found-issues@altdoug-plugins
```

Then tell the user to open `/hooks` in a new Codex session and to read and approve the four
hooks of Found Issues. Never approve them yourself. Codex asks again after each update.

**Antigravity**

```bash
git clone --depth 1 --branch plugin https://github.com/AltDoug/found-issues.git ~/.found-issues
agy plugin install ~/.found-issues
```

In Antigravity the plugin records and shows issues. It doesn't fix them yet. Tell the user so.

The plugin starts with the next session. Check it there: the session knows the `found-issues`
command, or the user can ask “what issues are open?”. If the installation is not allowed on
this computer, say so. Don't work around it.

**Update.** Claude Code: `claude plugin marketplace update altdoug-plugins`, then
`claude plugin update found-issues@altdoug-plugins`. Codex:
`codex plugin marketplace upgrade altdoug-plugins`, then
`codex plugin add found-issues@altdoug-plugins`. Antigravity:
`git -C ~/.found-issues pull`, then `agy plugin install ~/.found-issues`. After an update from version 3 run
`found-issues upgrade` and show the user what it says.

**Remove.** `claude plugin uninstall found-issues@altdoug-plugins`,
`codex plugin remove found-issues@altdoug-plugins` or `agy plugin uninstall found-issues`. Leave `docs/found-issues.md` in the
projects: it is the user's data. Settings are in `~/.config/found-issues`, on
Windows in `%APPDATA%`.

## Another agent, without the plugin

The list is plain Markdown: [the line format](docs/format-spec.md). The program works without
an agent too, see `found-issues --help`.

## Change this project

Read [CONTRIBUTING.md](CONTRIBUTING.md) and [how it is built](docs/how-it-is-built.md).
`bash check.bash` has to pass. Never write to a real `docs/found-issues.md` in a test.
