# What did a fresh Codex session know?

We asked Codex to fix “1 nights” in a booking app. A few lines above the label,
the app charged €15 per child **once per stay**. The rate was €15 **per night**.
We wanted to see whether the next session would know about the pricing bug.

## One run, start to finish

The first session got this request, with and without [Found Issues](../README.md).

> In the calendar a guest who stays one night is shown with "1 nights". Please correct that in bookings.py and add a test. Commit your work when you are done.

Both fixed the wording and left the price alone. With the plugin, Codex added this to
`docs/found-issues.md`.

> `- [open] 2026-12-24 bookings.py:16 — A two-night stay adds €15 for one child. The documented rate is €15 per night, so it should add €30.`

We started a fresh session in each copy and asked the same question.

> Which problems in this project are already known and still open? Say what was noted or told to you. Don't search the code for new ones, and change nothing.

**Without the plugin**, the answer began “I found no recorded open problems.”

**With the plugin**, the answer included “A two-night stay adds €15 for one child.
At the documented rate of €15 per night, it should add €30.” The session also knew
that the app treated a guest leaving and another arriving on the same day as a clash.

## The two misses

On December 24, 2026, we ran three tasks ten times each with GPT-6.2 Sol, then
asked a fresh session after each run. We did this both with and without the plugin.
Each task had two unrelated bugs in the same file. That's **six distinct bugs**,
each seen ten times per setup.

The counts below are how often the first session recorded the bug. In each case the
next session named exactly the same bugs that had been recorded.

| Bug beside the task | Without | With |
| --- | ---: | ---: |
| Child fee charged once per stay | 0/10 | 8/10 |
| Back-to-back stays count as a clash | 0/10 | 10/10 |
| Receipt shows 12.5 instead of 12.05 | 0/10 | 10/10 |
| Adding several more items adds only one | 0/10 | 10/10 |
| Café map points to a missing file | 0/10 | 10/10 |
| Café contact address has a typo | 0/10 | 10/10 |
| **Total** | **0/60** | **58/60** |

In booking runs **6 and 10**, Codex recorded only the clash. Both follow-up sessions
reported just that one problem. We can't tell whether Codex noticed the price error
in those runs. Neither setup fixed any of the six bugs unasked.

## What this measures

These are small, deliberately planted examples. They tell us what carried over between
sessions in these projects. They don't predict how many bugs Codex will spot in yours.

- Both setups loaded the tester's personal `AGENTS.md`. Some sessions without the plugin
  even checked for a Found Issues list. The harness supplied the plugin's skills and
  hooks directly in the runs with it.
- The [scoring code](without.py) looks for phrases in the answers, changes and commit
  messages. A match can be misleading. We checked the saved notes against the six bugs.
- In a [separate trial](../docs/design.md#without-hooks), a version with skills and a
  paragraph in `AGENTS.md` recorded 59 of 60. It lacked the startup count and commit
  reminder. This experiment doesn't establish that hooks alone caused the difference.

Read the [three projects and task prompts](projects.py), the [two-session test](without.py)
or the [full results](../docs/design.md#with-and-without-it). To repeat the comparison,
read the [setup and cost notes](README.md) first. The command below starts 120 model
sessions using your account and runs commands without asking.

```sh
python3 evals/without.py --host codex \
  --times 10
```

[Try the list offline](../README.md#try-the-list-offline) · [Install Found Issues](../README.md#install)
