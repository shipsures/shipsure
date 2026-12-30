# 2026-12-30 — fix/eval-reply-detection

## Done

- **Found why the evaluation scored 0 of 16** (run 52173258229, 2026-12-28) and why spike S1 (run 52402005996) ran into its 340-minute limit: every case failed with `no_reply`, although the agent made its calls.
- **Cause:** since the redesign (#91) the chat shows the author label and a screen-reader colon as separate elements. `innerText` puts a line break between them ("Assistenten\n:\n…"), so the suite's marker `Assistenten:` never matched and each case waited 20 minutes. Confirmed in headless Chrome with the same markup.
- **Fix:** the marker is now `/Assistenten\s*:/`. The checks are unchanged.

## Next

- Run spike S1 again after this deploy: `gh workflow run deploy -f environment=staging -f keep_hours=1 -f eval=all`.
- The S1 run of 2026-12-28 has no usable results.

## Also in this pull request

- **minimatch 11.0.30** (GHSA-p9q2-3w37-w9wr, OSV scan): lockfile only.
- **A 14-day scan exception for the sandbox image** (decision 0054, owner's choice). CVE-2026-157324 (busybox) and CVE-2026-120664 (OpenSSL) have no Alpine fix yet. `.github/grype-sandbox.yaml` names the exact packages and versions, and `scripts/scan-image.sh` applies them to the sandbox image only, up to 2027-01-13.
- **Tested locally** with grype 0.124.0 on an SBOM of the same packages:
  - without the exception, exit 2;
  - sandbox, exit 0, and the Medium findings are still listed;
  - any other image, exit 2;
  - with a past expiry date, exit 2.
- **Remove the exception** as soon as Alpine ships fixed busybox and OpenSSL.
