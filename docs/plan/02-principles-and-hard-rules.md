## Principles and hard rules

Fifteen rules hold across every component. A design or shortcut that breaks one is wrong, however convenient.

1. **Customer code never runs in the control plane.** It runs only in build sandboxes and in isolated production compute.
2. **One road to production.** Nothing reaches production except through the deploy pipeline, and nothing passes the pipeline without a gate decision.
3. **Sign-offs bind to a commit.** A critical change deploys only with a recorded human sign-off for its exact commit. Any new commit voids the sign-off.
4. **The agent holds no production access.** Sandboxes receive short-lived, narrowly scoped tokens and no cloud keys.
5. **Least privilege at runtime.** An app’s runtime identity can reach only the resources its manifest declares.
6. **Layered tenant isolation.** Customers are separated at five levels: account or subscription, compute, network, identity and data.
7. **Provider neutrality.** The manifest and app code never name a cloud. AWS and Azure implement one shared interface.
8. **Everything is recorded.** The audit log captures who asked, what the agent changed, what the gate decided, who signed off and what deployed. It is append-only.
9. **Reversible by default.** Every release can return to the previous image. Database changes stay compatible with the previous release.
10. **Fail closed.** If the gate, a scanner or the classifier errors, the change is treated as critical.
11. **Honest about humans.** The interface says when a person is reviewing. Human work is never presented as AI.
12. **Plain language for customers.** No customer needs to read code, a diff or cloud terminology to use the product.
13. **Cost shown before commitment.** A change that adds a paid resource shows its estimated monthly cost before it ships.
14. **Risky features come pre-built.** Login, payments, email, SMS and file uploads are reviewed modules. The agent composes them and does not rewrite them.
15. **Secrets live in the secret store only.** Never in a repository, a log, a prompt or a committed environment file.
