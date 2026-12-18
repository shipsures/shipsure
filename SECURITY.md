# Security policy

## Reporting a vulnerability

Please **do not open a public issue** for a security problem.

Report it privately through GitHub: on this repository, open **Security → Report a vulnerability**. You will get a reply as soon as we have looked at it.

Include what you found, how to reproduce it, and what an attacker could do with it.

## Scope

Shipsure is in early development (Phase 0) and runs no production service yet. Reports about this repository's code, its CI configuration and its infrastructure code are welcome.

## How we handle security

- The platform is built to OWASP ASVS Level 2, and Level 3 for sign-in, tenant separation, the safety gate, sign-off and the deploy pipeline.
- The threat model lives in `docs/threat-model/` and is updated at the start of every phase.
- Every pull request is scanned for secrets, vulnerable dependencies and code issues, and a high or critical finding blocks the merge.
- Security does not rely on this code being secret.

Shipsure holds no security certification. We will never claim one we do not hold.
