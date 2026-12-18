#!/usr/bin/env python3
"""Summarise an OpenTofu plan without values (public CI logs, decision 0016).

Reads `tofu show -json <plan>` on stdin and prints Markdown: counts and the
address and action of each changed resource. Never prints attribute values,
so account ids, ARNs and emails cannot leak into a public log or comment.
"""
import json, sys

plan = json.load(sys.stdin)
rows, counts = [], {"import": 0, "create": 0, "update": 0, "delete": 0, "replace": 0}
for rc in plan.get("resource_changes", []):
    actions = rc["change"]["actions"]
    importing = bool(rc["change"].get("importing"))
    if actions in (["no-op"], ["read"]) and not importing:
        continue
    if actions == ["create", "delete"] or actions == ["delete", "create"]:
        kind = "replace"
    elif "create" in actions:
        kind = "create"
    elif "delete" in actions:
        kind = "delete"
    elif "update" in actions:
        kind = "update"
    else:
        kind = "import"
    if importing:
        counts["import"] += 1
    if kind != "import":
        counts[kind] += 1
    rows.append((kind + (" (import)" if importing and kind != "import" else ""), rc["address"]))

drift = [d["address"] for d in plan.get("resource_drift", [])]
print(f"**{counts['import']} to import, {counts['create']} to add, {counts['update']} to change, "
      f"{counts['replace']} to replace, {counts['delete']} to destroy.**\n")
if rows:
    print("| Action | Resource |\n| --- | --- |")
    for kind, addr in sorted(rows, key=lambda r: (r[0], r[1])):
        print(f"| {kind} | `{addr}` |")
else:
    print("No changes. Infrastructure matches the code.")
if drift:
    print("\nChanged outside OpenTofu since the last apply (drift):\n")
    for a in sorted(drift):
        print(f"- `{a}`")
