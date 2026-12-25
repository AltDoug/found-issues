# Trials with real models

The tests in `tests/` check the program. They start no model. The trials here check what
models do with its texts: the lines at the start of a session, the skills and the two agent
guides. Run the matching one before you change such a text, and again after it.

| Trial | Question | Time and cost for one host |
| --- | --- | --- |
| `sessions.py` | Do sessions record what they notice, close what they solve, and otherwise hear nothing? | 5 minutes, about $3 |
| `without.py` | What is left of a noticed problem with and without the plugin, and does “fix them” solve it? | 5 minutes for 120 short sessions, then 5 minutes, about $8, for the fixes. Codex is slower: 10 minutes for 60 |
| `texts.py` | Are guides, settings, notes and emails corrected without falling into traps? | 5 minutes, about $4 |
| `bugs.py` | Do real bugs of public projects end in a right pull request? | an hour, about $1 a bug |
| `checks.py` | Does the check agent stop wrong fixes and pass right ones? | 20 minutes, about $8 |

```bash
bash build.bash --bins --example gh
python3 evals/sessions.py claude        # or codex or antigravity
python3 evals/bugs.py ready             # no model: can every bug be graded here?
python3 evals/bugs.py claude qs chi
python3 evals/without.py --times 5      # then again with --fix and the folder that its last line names
```

You need a signed-in `claude`, `codex` or `agy`. `bugs.py` and `checks.py` also need `uv`, `npm`
and `go`, and they download the projects. The costs are list prices, a subscription covers
them.

**Nothing of yours is touched.** Every session starts in a new small project in a temporary
folder, without your settings, plugins and hooks. For Antigravity that takes a Mac, because it can't
be told to leave them out: there macOS hides them. GitHub is played by a stand-in. The agents
do run commands without asking, and those of the public projects too. Use a computer where
you would build such projects anyway.

**Read the results, don't only count them.** The last line names the folder with every
answer and change. A fix can pass all tests and still break something, and it can fail the
real project's tests because they ask for more than the report. The last measured results are
in [the design](../docs/design.md#before-400-goes-out), those of `without.py` [next to them](../docs/design.md#with-and-without-it).
