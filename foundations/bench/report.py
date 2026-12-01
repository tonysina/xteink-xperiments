#!/usr/bin/env python3
"""report.py result.jsonl... -> Markdown table per metric (idf vs rust side by side)."""
import json, sys
from collections import defaultdict
def pct(v, p):
    v = sorted(v); return v[min(len(v) - 1, int(p * len(v)))] if p < 1 else v[-1]
def med(v):
    v = sorted(v); n = len(v); return v[n // 2] if n % 2 else (v[n // 2 - 1] + v[n // 2]) / 2
def report(paths):
    d, units = defaultdict(list), {}
    for p in paths:
        for l in open(p):
            r = json.loads(l)
            if r.get("type") == "m":
                m = r["m"]; d[(m["m"], m["stage"], m["env"], m["build"])].append(m["v"]); units[m["m"]] = m["u"]
    out = []
    for name in sorted({k[0] for k in d}):
        out += ["### %s (%s)" % (name, units[name]), "",
                "| stage | env | idf n | idf median | idf p95 | idf min | idf max | rust n | rust median | rust p95 | rust min | rust max | ratio rust/idf |",
                "|---|---|---|---|---|---|---|---|---|---|---|---|---|"]
        for stage, env in sorted({k[1:3] for k in d if k[0] == name}):
            row, meds = [stage or "-", env], {}
            for b in ("idf", "rust"):
                v = d.get((name, stage, env, b))
                if v:
                    meds[b] = med(v); row += [str(len(v))] + ["%.4g" % x for x in (meds[b], pct(v, .95), min(v), max(v))]
                else: row += ["0", "-", "-", "-", "-"]
            row.append("%.2f" % (meds["rust"] / meds["idf"]) if len(meds) == 2 and meds["idf"] else "-")
            out.append("| " + " | ".join(row) + " |")
        out.append("")
    return "\n".join(out)
if __name__ == "__main__":
    if len(sys.argv) < 2: sys.exit(__doc__)
    print(report(sys.argv[1:]))
