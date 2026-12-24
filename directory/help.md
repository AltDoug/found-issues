## What is different in this edition

This is the edition for the plugin directory of ChatGPT and Codex. It has no hooks, because
that directory takes none. So:

- A session knows about the list from one paragraph in your `AGENTS.md`. The setup adds it if
  you agree. Without it Codex often forgets to write a problem down.
- A session doesn't start with the number of open issues. Ask “What issues are open?”
- Every pull request waits for you.

The [edition with hooks](https://github.com/AltDoug/found-issues#install) does these things
by itself. You need only one of the two.

## Your data

The program runs on your computer, runs no model and collects nothing. It uses your own `git`
and `gh` when you ask for a fix. [Privacy](https://github.com/AltDoug/found-issues/blob/main/docs/privacy.md)
