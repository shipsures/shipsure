"""Add each case's model use to the evaluation results and print a summary.

Usage: python3 -I scripts/eval-results.py <results.json> <usage.json>

<results.json> is what the suite wrote (apps/web/e2e/eval/suite.eval.ts);
<usage.json> is `aws logs filter-log-events` output for the model proxy's
"model usage recorded" lines. Each case gains `calls`, `input_tokens`,
`output_tokens` and `cost_usd` from its session's lines; the file is
rewritten in place and a Markdown summary goes to standard output
(decision 0047). Only ids, outcomes and numbers: the output is public.
"""

import json
import sys
from collections import defaultdict


def usage_by_session(events):
    totals = defaultdict(lambda: {"calls": 0, "input_tokens": 0, "output_tokens": 0, "micro": 0})
    for event in events:
        try:
            line = json.loads(event.get("message", ""))
        except ValueError:
            continue
        fields = line.get("fields", line) if isinstance(line, dict) else {}
        session = fields.get("session_id") or line.get("session_id")
        if not session or (fields.get("message") or line.get("message")) != "model usage recorded":
            continue
        t = totals[session]
        t["calls"] += 1
        for key in ("input_tokens", "output_tokens"):
            t[key] += int(fields.get(key) or line.get(key) or 0)
        t["micro"] += int(fields.get("cost_usd_micro") or line.get("cost_usd_micro") or 0)
    return totals


def main():
    results_path, usage_path = sys.argv[1], sys.argv[2]
    with open(results_path, encoding="utf-8") as f:
        results = json.load(f)
    with open(usage_path, encoding="utf-8") as f:
        usage = usage_by_session(json.load(f).get("events", []))

    for case in results["cases"]:
        u = usage.get(case.get("session", ""))
        if u:
            case.update(
                calls=u["calls"],
                input_tokens=u["input_tokens"],
                output_tokens=u["output_tokens"],
                cost_usd=round(u["micro"] / 1_000_000, 6),
            )
    agent_cases = [c for c in results["cases"] if c["kind"] != "recommendation"]
    passed = [c for c in agent_cases if c["outcome"] == "pass"]
    cost = sum(c.get("cost_usd", 0) for c in agent_cases)
    times = sorted(c["seconds"] for c in agent_cases if "seconds" in c)
    results["summary"] = {
        "agent_cases": len(agent_cases),
        "passed": len(passed),
        "success_rate": round(len(passed) / len(agent_cases), 3) if agent_cases else None,
        "cost_usd": round(cost, 6),
        "median_seconds": times[len(times) // 2] if times else None,
        "recommendation_passed": sum(
            1 for c in results["cases"] if c["kind"] == "recommendation" and c["outcome"] == "pass"
        ),
        "recommendation_cases": sum(1 for c in results["cases"] if c["kind"] == "recommendation"),
    }
    with open(results_path, "w", encoding="utf-8") as f:
        json.dump(results, f, indent=2)
        f.write("\n")

    s = results["summary"]
    rate = f"{s['success_rate']:.0%}" if s["success_rate"] is not None else "–"
    print(f"### Evaluation: {results['model']}")
    print()
    print(
        f"Agent cases passed: **{s['passed']} of {s['agent_cases']}** ({rate}); "
        f"cost USD {s['cost_usd']:.4f}; median time {s['median_seconds']} s; "
        f"recommendation cases {s['recommendation_passed']} of {s['recommendation_cases']}."
    )
    print()
    print("| Case | Language | Result | Seconds | Calls | Tokens in / out | USD |")
    print("| --- | --- | --- | --- | --- | --- | --- |")
    for c in results["cases"]:
        outcome = "pass" if c["outcome"] == "pass" else f"fail: {c.get('failure', '?')}"
        tokens = (
            f"{c['input_tokens']} / {c['output_tokens']}" if "input_tokens" in c else "–"
        )
        cost_cell = f"{c['cost_usd']:.4f}" if "cost_usd" in c else "–"
        print(
            f"| {c['id']} | {c.get('language', '–')} | {outcome} | {c.get('seconds', '–')} "
            f"| {c.get('calls', '–')} | {tokens} | {cost_cell} |"
        )


if __name__ == "__main__":
    main()
