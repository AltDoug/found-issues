# The line format

One issue is one line in `docs/found-issues.md`. The `found-issues` command writes it. You can
read and change it with any editor, and other tools can read it too.

```
- [open] [!] 2026-12-01 src/export.ts:88 — an empty list exports no header, and it should (decide: which header?)
  status  ^  date       place            — what happens                                     tags
          critical
```

| Part | |
| --- | --- |
| Status | `[open]`, `[deferred]` (not now) or `[fixed]`, always lower case |
| Critical | `[!]`, only if it can't wait. A person closes such an entry |
| Date | The day it was recorded, `YYYY-MM-DD` |
| Place | `path/file.ext:line` or `path/file.ext`, seen from the folder that holds `docs`. Or a topic, such as `Welcome email` |
| Separator | ` — `, an em dash with a space on both sides |
| Description | What happens, and what should happen |
| Tags | `(name: value)`, only at the end of the line. A value holds no round brackets |

Lines that don't look like this stay as they are and don't count as issues.

## Tags

| Tag | Meaning | Written by |
| --- | --- | --- |
| `(suggested: …)` | Somebody's idea for a solution. Nobody has checked it | `log` |
| `(decide: …)` | A question that only the user can answer | `ask` |
| `(decided: …)` | The answer | `answer` |
| `(reason: …)` | Why not now | `later` |
| `(until: date:2027-01-31)` | The entry counts again from that day | `later` |
| `(hold: …)` | A person has to look before it closes | version 3 |
| `(closure: …)` | Why it was closed without a change | `close ID 'why'` |
| `(verified: ai)` / `(verified: review)` | Closed by an agent / with the user's word | `close` |
| `(fixed: 2026-12-02)` | The day it was closed | `close` |

A closed entry always has `verified` and `fixed`. Unknown tags stay. These come from version 3
and still mean something: `PR`, `commit`, `mute-until`, `renamed-from`. The others, such as
`fix`, `manual`, `touched`, `defer-cycle`, `autofix-failed`, `PR-auto` and `commit-auto`, are kept
and ignored.

## The ID

`found-issues list` shows a short ID, such as `k3fw`. It isn't in the file. It is a checksum of
everything from the date to the description, so it stays the same when the status or the tags
change, in every branch and on every computer. If two IDs begin alike, the list shows more
letters.

Because of that, change the description only for an entry that nobody works on: it
becomes another entry.

## Where the file is

- `docs/found-issues.md` in the project. If that is missing and there is a `.found-issues.md`
  at the top, that one.
- A part of a large project can have its own. The nearest one above the current folder counts.
- A folder without Git: `.found-issues.md` there.
- A private list is in the project's Git folder and never in a commit.

## Two branches

Git can't merge two changed lists by itself if the lines touch. `found-issues merge` does it entry
by entry: nothing gets lost, and a closed entry stays closed.

## For scripts

`found-issues list --json --status open` gives the entries as JSON. `id` is the ID of the entry.
Commands and answers use its beginning. It is worked out from the entry and not in the file.
A line starts an entry if it matches this:

```
^- \[(open|deferred|fixed)\]( \[!\])? [0-9]{4}-[0-9]{2}-[0-9]{2} 
```
