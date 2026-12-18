#!/usr/bin/env python3
"""Look up AWS list prices from the official AWS Price List bulk files.

Usage:
  python3 -I scripts/aws-price-lookup.py <ServiceCode> <region> <regex> [<regex> ...]

Example:
  python3 -I scripts/aws-price-lookup.py AmazonECS eu-north-1 'Fargate' 'ARM'

Prints on-demand USD unit prices whose usage type, description, operation or
product family match every regex. Files are cached in $PRICE_CACHE
(default: ./.price-cache, which is git-ignored).
No AWS credentials are needed; the Price List bulk files are public.
"""
import json, os, re, sys, urllib.request

BASE = "https://pricing.us-east-1.amazonaws.com"

def fetch(url, path):
    if not os.path.exists(path):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with urllib.request.urlopen(url, timeout=120) as r, open(path, "wb") as f:
            f.write(r.read())
    with open(path) as f:
        return json.load(f)

def main():
    if len(sys.argv) < 4:
        sys.exit(__doc__)
    service, region, pats = sys.argv[1], sys.argv[2], [re.compile(p, re.I) for p in sys.argv[3:]]
    cache = os.environ.get("PRICE_CACHE", ".price-cache")
    idx = fetch(f"{BASE}/offers/v1.0/aws/{service}/current/region_index.json",
                f"{cache}/{service}-region_index.json")
    reg = idx["regions"].get(region)
    if not reg:
        sys.exit(f"{service} has no price file for {region}. Regions: {', '.join(sorted(idx['regions']))}")
    data = fetch(BASE + reg["currentVersionUrl"], f"{cache}/{service}-{region}.json")
    print(f"# {service} {region} version {data.get('version')} published {data.get('publicationDate')}")
    products, seen = data.get("products", {}), set()
    for sku, terms in data.get("terms", {}).get("OnDemand", {}).items():
        a = products.get(sku, {}).get("attributes", {})
        fam = products.get(sku, {}).get("productFamily", "")
        for t in terms.values():
            for pd in t["priceDimensions"].values():
                text = f"{a.get('usagetype','')} | {pd.get('description','')} | {a.get('operation','')} | {fam}"
                if all(p.search(text) for p in pats):
                    line = f"{pd['pricePerUnit'].get('USD'):>14} /{pd['unit']:<14} [{pd.get('beginRange')}-{pd.get('endRange')}] {text}"
                    if line not in seen:
                        seen.add(line)
                        print(line)

if __name__ == "__main__":
    main()
