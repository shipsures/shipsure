#!/usr/bin/env python3
"""Compare the model proxy's price table with the AWS Price List (decision
0045 §6): the deploy fails if a price differs.

Usage: python3 -I scripts/check-model-prices.py <tofu-outputs.json>

Reads `models.value.allowed` (model id -> USD per million tokens, input and
output) and the public Price List file for Amazon Bedrock in eu-north-1
(no credentials needed). Standard on-demand prices only.
"""
import json, sys, urllib.request
from decimal import Decimal

URL = "https://pricing.us-east-1.amazonaws.com/offers/v1.0/aws/AmazonBedrock/current/eu-north-1/index.json"

# Bedrock model id -> the Price List usage type prefix of its standard
# on-demand token prices in eu-north-1 (checked 2026-12-24).
USAGE = {
    "qwen.qwen3-coder-480b-a35b-v1:0": "EUN1-Qwen3Coder-480B-A35B",
    "mistral.devstral-2-123b": "EUN1-mistral.devstral-2-123b",
    "deepseek.v3.2": "EUN1-deepseek.v3.2",
}


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    with open(sys.argv[1], encoding="utf-8") as f:
        allowed = json.load(f)["models"]["value"]["allowed"]
    with urllib.request.urlopen(URL, timeout=120) as r:
        offer = json.load(r)
    by_usage = {}
    for sku, product in offer["products"].items():
        usage = product.get("attributes", {}).get("usagetype", "")
        for term in offer["terms"].get("OnDemand", {}).get(sku, {}).values():
            for dim in term["priceDimensions"].values():
                if dim.get("unit") == "1K tokens":
                    by_usage[usage] = Decimal(dim["pricePerUnit"]["USD"]) * 1000
    failed = False
    for model, price in sorted(allowed.items()):
        prefix = USAGE.get(model)
        if prefix is None:
            print(f"FAIL {model}: no Price List usage type known")
            failed = True
            continue
        for side in ("input", "output"):
            listed = by_usage.get(f"{prefix}-{side}-tokens")
            ours = Decimal(price[f"{side}_usd_per_million"])
            if listed is None:
                print(f"FAIL {model} {side}: not in the Price List")
                failed = True
            elif listed.normalize() != ours.normalize():
                print(f"FAIL {model} {side}: ours {ours}, AWS {listed.normalize()} USD per million tokens")
                failed = True
            else:
                print(f"ok   {model} {side}: {ours} USD per million tokens")
    if failed:
        sys.exit("model prices differ from the AWS Price List; update infra/modules/platform-runtime/variables.tf")


if __name__ == "__main__":
    main()
