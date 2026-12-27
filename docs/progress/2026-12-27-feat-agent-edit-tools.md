# 2026-12-27 — feat/agent-edit-tools

## Done

- **Diagnosed the owner's stopped request** (session `…vyy4`): the agent kept rewriting one large file whole, every attempt hit the 4,096-token cap, and three identical `read_file` calls between attempts tripped the loop guard.
- **Added `edit_file` and `append_to_file`** (decision 0053), with the same path, protection, link and size checks as `write_file`. They report the "changing" activity.
- **Updated the instructions and the cut-off note** to use them.
- **Tests:** a new tools test (edit once, not found, more than once, missing file, protected file, append and create, size limit) and link-escape cases for both tools. Runner vitest 65 passed, tsc and eslint clean.

## Next

- Staging: send the owner's request again and confirm it finishes; look for `edit_file` in the agent's calls.
- Spike S1 (all three models) after this deploy.
