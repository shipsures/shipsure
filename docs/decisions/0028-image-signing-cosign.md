# 0028. Container images are signed with Sigstore cosign (keyless)

- Status: Accepted (owner, 2026-12-19)
- Date: 2026-12-19
- Deciders: owner
- Implements: brief §5 Supply chain ("image scan, SBOM, signing, signature verified at deploy"); threat TM-021

## Context

The brief requires every platform image to be signed and the signature verified at deploy. No tool had been chosen. The owner considered two:

- **Sigstore cosign, keyless.** The GitHub Actions workflow signs with a short-lived certificate tied to its own OIDC identity, so there is no signing key to store, rotate or leak. Each signature is recorded in Sigstore's public transparency log (Rekor).
- **AWS Signer through ECR managed signing.** Signatures stay inside AWS; ECR signs on push with a Signer profile kept in OpenTofu. Verification needs the `notation` CLI with the AWS Signer plugin, plus a further AWS resource and more IAM scope for the deploy roles.

## Decision

Use **cosign keyless** (pinned in `mise.toml`).

- The deploy workflow (`.github/workflows/deploy.yml`) builds and scans each image, pushes it to the cp-dev ECR repository, and signs it **by digest**.
- Before any environment uses an image, the deploy job verifies the signature and refuses the image unless the certificate names exactly this repository's deploy workflow on `main` (`--certificate-identity https://github.com/shipsures/shipsure/.github/workflows/deploy.yml@refs/heads/main`) and GitHub's OIDC issuer.
- Images are referred to only by digest from build to deploy; ECR tags are immutable.
- Only the signature goes to the public log, not an SBOM attestation: an attestation would publish the image's registry address, which contains an account id (decision 0016). SBOMs are kept as workflow artifacts.

## Consequences

- The public log shows the repository, workflow, commit and image digest of each signature. The repository is public, so this reveals nothing new. The signed payload, which names the registry, is stored in ECR, not in the log; the log holds only its hash.
- Signing and verification need the public Sigstore services. If they are down, the deploy fails closed (hard rule 10).
- ECS does not verify signatures itself; verification is a step in the one deploy pipeline (hard rule 2). Revisit if ECS gains native verification.
