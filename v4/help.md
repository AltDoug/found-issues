# Found Issues

Your agent notices problems while it does something else. Found Issues writes
them down once, brings them back when they matter and takes them off the list
when they are solved. Everything stays in one Markdown file in your project.

## Every day

You don't have to do anything. In a session you can say:

- “What issues are open?”
- “Remember that the price in the welcome email is old.”
- “Close the one about the empty export, I checked it.”
- “Keep the list private in this project.”

## Where things are

- **The list** is `docs/found-issues.md`. It is part of your project and travels
  with each branch. The branch that fixes a problem also closes it.
- **Private or off.** A private list stays in this copy of the project and is
  never part of a commit. Off means no list and no notes.
- **Settings** are in `~/.config/found-issues` (on Windows in `%APPDATA%`) and in
  the project's Git folder. A project you download can't change them.

## What it doesn't do

It runs no model by itself, sends nothing anywhere, and never merges or publishes
anything. It says a few lines at the start of a session and stays quiet otherwise,
unless a commit changes the lines of a problem that is still open.

## In a terminal

`found-issues --help` shows all commands. They work without an agent.
