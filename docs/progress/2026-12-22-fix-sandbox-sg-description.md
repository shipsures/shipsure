# 2026-12-22 · fix/sandbox-sg-description

## Done

- The first deploy after M1.6 (run 50919772013) failed while applying the runtime layer. AWS refused the preview proxy's HTTPS egress rule, because its description contained an apostrophe ("a session's task"), and security group rule descriptions allow only letters, digits, spaces and `._-:/()#,@[]+=&;{}!$*`. `tofu validate` and the plan cannot catch this; only the API call does.
- The description is reworded. Every other description in `sandbox.tf` was checked against the allowed characters.
- `bootstrap-apply` for M1.6 succeeded on 2026-12-21 (run 50919771991): the sandbox VPC, the boundaries and DNS Firewall permissions are in place.

## Next

1. The deploy that follows this merge runs the M1.5 GitHub check, the M1.6 sandbox probe and the preview browser test.
2. Record the results, `sandbox_ready_seconds` and the cost per sandbox hour.
