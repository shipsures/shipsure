# Progress: agent answers under the 60-second idle limit (fix/agent-long-tool-calls)

- **What happened:** the owner's second webshop request (session `…g3mjqh`) failed with "Något gick fel" after 448 seconds and 46 model calls. The runner logged `agent failed` (`TypeError`) 63 seconds into a call that the proxy later recorded at 8,192 output tokens and 92 seconds.
- **Cause (measured):**
  - Bedrock sends a tool call's input in one piece at the end (Qwen3 Coder, direct ConverseStream test: no event for 16 seconds while 4,000 tokens were written);
  - CloudFront and the load balancer drop a connection after 60 silent seconds;
  - on staging the model writes 90 to 120 tokens a second.
  - The same error ended session `…nhjz5q` earlier, which #90 put down to cut-off answers alone.
- **Done:**
  - at most 4,096 output tokens per answer, in the runner and at the proxy (decision 0051);
  - instructions ask for files of at most about 250 lines;
  - a dropped connection goes back to the model with the cut-off note, at most twice per request;
  - tests: `agent.test.ts` ("a connection dropped while the model writes"); the proxy's cap test uses 4,096.
- **Checked locally:** agent-runner vitest (60), tsc, eslint; `tofu fmt`; the docs check.
- **Not run:** a staging run with the new cap. The next eval shows whether big requests finish.
- **Next:** if larger answers are needed, a CloudFront quota increase (up to 180 seconds) is the owner's call.
