# 0044. The agent framework: the AI SDK, talking only to the model proxy (M1.8)

- Status: Accepted (PR #76, merged 2026-12-24 under the owner's standing instruction to merge when every check passes)
- Date: 2026-12-24
- Deciders: owner
- Builds on: 0033 (a model-neutral agent on Bedrock), 0041 (sandboxes and the egress proxy), 0045 (the model proxy)
- Amends:
  - `AGENTS.md` §4: the stack line names the framework;
  - `docs/plan/08-builder-chat-agent-and-build-sandbox.md`: the runner's framework.

## Context

Decision 0033 replaced the Claude Agent SDK with "an agent framework that is not tied to one model vendor, chosen in its own decision note at the start of M1.8". Its criteria:
- maintained;
- supports Bedrock, tool use and streaming;
- open licence.

There is one more constraint from 0041 and TM-015: the sandbox holds no AWS credentials. So the runner reaches models only through the platform's model proxy (0045), with a per-session credential. A framework that signs AWS requests itself, or searches for AWS credentials, works against that.

Checked on the npm registry on 2026-12-24:

| Framework | Package and version | Licence | Last release | Model support | Fit |
| --- | --- | --- | --- | --- | --- |
| **AI SDK** (Vercel) | `ai` 7.1.20, `@ai-sdk/amazon-bedrock` 5.0.172 | Apache-2.0 | 2026-12-23 | Bedrock, OpenAI-compatible, Anthropic, Mistral and others behind one provider interface | Tool loop agent (`ToolLoopAgent`, `stopWhen`, `prepareStep`, `onStepFinish`), streaming, typed tools with Zod. The Bedrock provider takes a `baseURL` and a bearer `apiKey`, so it talks to the model proxy and never signs with AWS keys. Dependencies: `aws4fetch` and the Smithy event-stream codec, with no AWS credential chain |
| Strands Agents (AWS) | `@strands-agents/sdk` 1.30.0 | Apache-2.0 | 2026-12-23 | Bedrock first; others through providers | Depends on `@aws-sdk/client-bedrock-runtime` and `@aws-sdk/credential-provider-node`, which look for AWS credentials in the environment, files and instance metadata. In the sandbox there are none to find, but the runner should not even look |
| Mastra | `@mastra/core` 1.91.0 | Apache-2.0 core; some code under an enterprise licence | 2026-12-24 | Many, through the AI SDK | Adds memory, workflows, RAG and evals the runner does not need, and is built on the AI SDK anyway |
| OpenAI Agents SDK | `@openai/agents` 0.25.0 | MIT | 2026-12-21 | OpenAI first; others through adapters | Pre-1.0, and its centre is OpenAI's own APIs |
| LangGraph.js | `@langchain/langgraph` 1.8.2 | MIT | 2026-12-22 | Many, through LangChain | A graph runtime: more structure and dependencies than a tool loop needs |

## Decision

1. **`apps/agent-runner` uses the AI SDK** (`ai` and `@ai-sdk/amazon-bedrock`), pinned to exact versions, with Zod for tool inputs. Updates come through Dependabot with its cooldown, like every other dependency.
   - The first pins are the newest releases at least seven days old (Dependabot's cooldown): `ai` 7.1.13 and `@ai-sdk/amazon-bedrock` 5.0.166, both from 2026-12-17. pnpm's release-age check refused 7.1.20, which was a day old, and no exception was added.
2. **The model is reached only through the model proxy.**
   - The Bedrock provider's `baseURL` points at the model proxy, and its `apiKey` is the session's proxy credential.
   - The model id the runner sends is the alias `agent`. The proxy maps it to the configured model (0045). The runner never names a model, a region or a cloud.
   - Switching vendors later, for example to Claude, is a proxy setting. If the proxy one day speaks another wire format (OpenAI-compatible, Anthropic), the runner swaps one provider package.
3. **The runner** (TypeScript, strict, runs only inside sandboxes):
   - **Untrusted input.** It reads its instructions from the template's `AGENTS.md`, the capability catalog and the module docs at the start of every session. It treats everything from the repository, tool output and the customer's text as untrusted input (TM-002): it is passed to the model as data, never merged into the system prompt.
   - **Tools, scoped to the session's working copy:**
     - list, read, search and write files inside the repository (paths are resolved and refused outside it, and the protected paths of plan section 7 are read-only);
     - run a command from a fixed list: install, build, test and lint for the template's stack;
     - no shell, no network tool. Package installs reach registries through the egress proxy, like everything else.
   - **Checkpoints.**
     - After each step that changed files, it runs the template's tests.
     - Only when they pass, it commits and pushes to `work/<session>`, and reports the checkpoint with two summaries: one in plain Swedish (or English) for the customer, and one technical for a reviewer.
   - **Loop detection.** The same failing test or the same tool call three times in a row, or 25 tool steps for one request, stops the loop. *(Amended by [0048](0048-agent-step-limit.md): 60 steps.)* The runner then asks the customer a plain-language question.
   - **Budgets.** A budget refusal from the proxy stops work, and the customer is told in plain language (0045).

## Consequences

- No AWS SDK and no credential lookup in the sandbox. The only secret in the runner is its own session credential.
- One maintained, widely used library with a small dependency tree. Its provider interface keeps the runner model-neutral as 0033 requires.
- The AI SDK is a library, not a product. Loop detection, checkpoints and the untrusted-input rules are our code, and get our tests.

## Alternatives considered

The table above. Strands is the closest second: maintained by AWS and Bedrock-native. Its credential chain and Bedrock-first shape are the reasons against it here. If the proxy's credential handling changes, it can be revisited.
