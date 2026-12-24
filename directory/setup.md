---
name: setup
description: Sets up Found Issues after it was installed. Use only when the user starts this setup or asks to set up or remove Found Issues.
---

Found Issues works best if every session knows about it. Codex reads `AGENTS.md` at every start, so one paragraph there is enough:

```
LINES
```

1. Look whether it is already in `~/.codex/AGENTS.md` (or in the folder of `CODEX_HOME`) or in the `AGENTS.md` of this project. If it is, or if this session began with a message from Found Issues, say that it is set up and stop.
2. Show the user the paragraph and ask where it should go: for all projects (`AGENTS.md` in the Codex folder, recommended) or only for this project (`AGENTS.md` in its top folder). Write nothing before their answer. If they already named the place, that is the answer.
3. Add it at the end of that file and leave everything else as it is. Make the file if there is none.
4. Tell the user in two sentences: from the next session on, problems that an agent notices are written to `docs/found-issues.md`, and “What issues are open?” shows them.

To remove it, take out that paragraph and nothing else.
