"""compare.py <results.json> [baseline.json]: tests that fail now but did not in the baseline.

The default baseline is data/latest.json, the last full run merged into main (stricter than data/baseline.json:
its failures are a subset).

Exit 1 when there are new failures or a test binary ended without a summary.
"""
import json, os, sys
new = json.load(open(sys.argv[1]))
base = json.load(open(sys.argv[2] if len(sys.argv) > 2 else os.path.join(os.path.dirname(__file__), "../data/latest.json")))["bins"]
known = {(k, t) for k, v in base.items() for t in v["failed"]}
bad = fixed = passed = 0
for k, v in new.items():
    s = v["sum"]
    passed += s[0] if s else 0
    if not s:
        bad += 1
        print("NO SUMMARY", k, v["rc"])
    for t, o in v["tests"].items():
        if o == "FAILED" and (k, t) not in known:
            bad += 1
            print("NEW FAILURE", k, t)
        fixed += o == "ok" and (k, t) in known
print(f"passed {passed}; new failures {bad}; baseline failures now passing {fixed}")
print("binaries not run:", sorted(set(base) - set(new)) or "none")
sys.exit(bool(bad))
