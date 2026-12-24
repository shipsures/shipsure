# Fix: security group rule descriptions (M1.8 staging run)

- The first staging deploy after #76 (run 51667637861) failed in "Plan and apply". EC2 refused the two new rules for the worker's internal listener with `InvalidParameterValue`: rule descriptions may not contain an apostrophe (CloudTrail showed the reason; the log cut it off).
- Both descriptions are rewritten without one. No other description in `infra/modules/platform-runtime` uses a character outside EC2's set.
- The rest of that run: images built and pushed; `platform-base` created the `shipsure-model-proxy` repository; destroy removed 201 resources.
- Still waiting: the owner's approval of `bootstrap-apply` (the Bedrock statement in the runtime boundary). Then the staging run proves M1.8.
