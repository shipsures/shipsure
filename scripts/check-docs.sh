#!/usr/bin/env bash
# Consistency check for project documentation.
# - required files exist
# - every relative markdown link resolves
# - every decision note is listed in docs/decisions/README.md
# - no public file links into private/ (decision 0017)
set -euo pipefail
cd "$(dirname "$0")/.."

python3 -I - <<'PY'
import pathlib, re, sys
root = pathlib.Path(".")
fail = []

required = ["AGENTS.md", "CLAUDE.md", "CURRENT_MILESTONE.md", "docs/BRIEF.md",
            "docs/plan/BUILD_PLAN.md", "docs/decisions/README.md",
            "docs/phases/ROADMAP.md", "docs/phases/_report-template.md"]
for f in required:
    if not (root / f).is_file():
        fail.append(f"missing required file: {f}")

link = re.compile(r"\[[^\]]*\]\(([^)\s]+)\)")
skip_dirs = {"node_modules", "target", ".git", "private", ".terraform"}
for md in root.rglob("*.md"):
    if skip_dirs & set(md.parts):
        continue
    text = md.read_text(encoding="utf-8")
    text = re.sub(r"```.*?```", "", text, flags=re.S)
    for target in link.findall(text):
        if re.match(r"^[a-z]+:", target) or target.startswith("#"):
            continue
        path = (md.parent / target.split("#")[0]).resolve()
        if "private" in path.relative_to(root.resolve()).parts if path.is_relative_to(root.resolve()) else False:
            fail.append(f"{md}: public file links into private/ -> {target}")
        elif not path.exists():
            fail.append(f"{md}: broken link -> {target}")

ddir = root / "docs/decisions"
index = (ddir / "README.md").read_text(encoding="utf-8")
notes = sorted(p.name for p in ddir.glob("[0-9][0-9][0-9][0-9]-*.md"))
for n in notes:
    if f"({n})" not in index:
        fail.append(f"decision {n} not listed in docs/decisions/README.md")
nums = [n[:4] for n in notes]
if len(nums) != len(set(nums)):
    fail.append("duplicate decision numbers")

if fail:
    print("check-docs: FAILED")
    for f in fail: print("  -", f)
    sys.exit(1)
print(f"check-docs: OK ({len(notes)} decisions)")
PY
