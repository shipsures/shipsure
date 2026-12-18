# 0026. Temporary CloudFront address until the domain is bought

- Status: Accepted (owner, 2026-12-18), **temporary**: ends when `shipsure.se` is registered
- Date: 2026-12-18
- Deciders: owner
- Amends: decision 0025 (domain deferred); brief §5 Data ("TLS 1.2 or later on every hop") for dev and staging only

## Context

The owner asked to use "an IP address for the moment" and buy the domain later. An IP address cannot carry a public TLS certificate (ACM does not issue certificates for IP addresses), and an ALB has no fixed IP. The closest equivalent is CloudFront's own address: each distribution gets `https://<id>.cloudfront.net` with a valid certificate, which browsers and Cognito callbacks accept.

Without a domain, the internal ALB cannot get a certificate, so the hop from CloudFront to the ALB cannot use TLS.

## Decision

Until the domain exists, **dev and staging only**:

- Users reach each environment at its `https://<id>.cloudfront.net` address (TLS from the browser to CloudFront).
- CloudFront reaches the **internal** ALB through a VPC origin over **HTTP**. The ALB has no public address and its security group admits only CloudFront's VPC origin, so this traffic never crosses the internet.
- Cognito callback and sign-out URLs use the `cloudfront.net` address.
- Session cookies stay `Secure` (the browser hop is HTTPS); CloudFront forwards `CloudFront-Forwarded-Proto: https`.

## Consequences

- A temporary, documented departure from "TLS on every hop". The threat model notes it under TM-038.
- **Ends when the domain is bought:** ACM certificates on the ALB, HTTPS on the VPC origin, environment subdomains (`dev.shipsure.se`, `staging.shipsure.se`), Cognito URLs updated; this note is then superseded.
- **Production never uses this** (cp-prod arrives in Phase 4, and requires the domain).
