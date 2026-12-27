# 0053. The agent changes files in parts

- Status: Accepted (owner, 2026-12-27: asked why the assistant kept failing on the same request and for it to work)
- Date: 2026-12-27
- Deciders: owner
- Amends: [0051](0051-agent-answers-under-the-idle-limit.md) (point 2, the agent's instructions)

## Context

- **The owner's request stopped again** (session `…vyy4`, 2026-12-27 20:56). The runner logged `agent stopped`, reason `repeated-call`, tool `read_file`, and the customer got "Jag kommer inte vidare …".
- **The proxy's usage log shows why.** Six of the model's answers reached the 4,096-token cap from 0051, and each was followed by a short `read_file` call. The model kept rewriting one large file whole with `write_file`. Each attempt was cut off, so the tool never ran. The model then read the file again. Three identical reads in a row tripped the loop guard (0044, three repeats), which did its job.
- **`write_file` needs the whole file.** A file over about 250 lines cannot be written under the 4,096-token cap, and the cut-off note's advice ("write smaller files") does not help when an existing file only needs a few lines changed.

## Decision

1. **Two more file tools,** with the same scope and checks as `write_file`: paths inside the working copy only, protected paths refused, links out of the app refused, and at most 200 KB per file:
   - `edit_file` replaces one exact piece of text, which must appear once, in an existing file;
   - `append_to_file` adds text to the end of a file, so a long new file is written in parts.
2. **The instructions and the cut-off note** tell the model to change existing files with `edit_file`, to write long files in parts, and, after a cut-off, not to read the same file again or retry the same large write.
3. **The loop guard is unchanged:** three identical calls in a row still stop the request.

## Consequences

- **A big change becomes several small tool calls,** each well under the 60-second idle limit (0051). Budgets (0045) are unchanged.
- **The tools fall under 0044 §3** ("list, read, search and write files"). They add no new reach: no shell, no network, no protected path.
- **The evaluation suite (0047)** runs on the next deploy, because the agent changed.
