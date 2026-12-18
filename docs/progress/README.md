# Progress notes

One file per pull request, named `YYYY-MM-DD-<branch>.md` (for example `2026-12-19-feat-m0-8-web.md`). Each note says what the pull request did, what it verified (command and result), what is next and anything blocked. See `AGENTS.md` §10.

Why separate files: every pull request used to add a line at the top of `CURRENT_MILESTONE.md`, so any two open pull requests conflicted. New files never conflict.

`CURRENT_MILESTONE.md` is refreshed from these notes in its own small pull request, opened only when no other pull request is open. Notes stay here as the history.
