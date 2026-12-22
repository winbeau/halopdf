"""compare.py <results.json> [baseline.json] [--accept <commit>]: check a full test run against the last merged one.

The baseline, data/latest.json, holds the name and outcome of every test. The comparison fails when a test fails, when
a test of the baseline is missing or has become ignored, when a test program did not run or did not finish, and when a
test passed only after a restart (see runtests.py). A test removed on purpose needs a line in data/deleted-tests.txt:
program, test (or * for the whole program) and the reason, separated by tabs.
--accept writes a run that passes the comparison as the new baseline and empties the list; git keeps the old lines.
"""
import json, os, sys

DATA = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../data")
LISTED = DATA + "/deleted-tests.txt"
args = sys.argv[1:]
commit = args.pop(args.index("--accept") + 1) if "--accept" in args else None
args = [a for a in args if a != "--accept"]
new = json.load(open(args[0]))
base = json.load(open(args[1] if len(args) > 1 else DATA + "/latest.json"))["bins"]
lines = [l.rstrip("\n") for l in open(LISTED)] if os.path.exists(LISTED) else []
listed = {tuple(l.split("\t")[:2]) for l in lines if l and not l.startswith("#")}
bad, used = [], set()


def deleted(key, test):
    hit = {(key, test), (key, "*")} & listed
    used.update(hit)
    return bool(hit)


places = {}  # by function name, to show where a missing test may have gone
for key, v in new.items():
    before = base.get(key, {})
    for test in v["tests"]:
        if test not in before.get("ok", []) and test not in before.get("ignored", []):
            places.setdefault(test.split("::")[-1], []).append(f"{key} {test}")
for key, v in new.items():
    before = base.get(key, {})
    known, was_ok = set(before.get("failed", [])), set(before.get("ok", []))
    if not v["sum"]:
        bad.append(f"NOT FINISHED {key}: ended with {v['rc']}")
    if v.get("unread"):
        bad.append(f"UNREAD {key}: {v['unread']} results were counted but not recognised in the output")
    bad += [f"CRASHED BEFORE THE RESTART {key}: {rc}" for rc in v.get("crashes", [])]
    bad += [f"FLAKY {key} {t}: failed before the restart, passes now" for t in v.get("flaky", [])]
    for test, outcome in v["tests"].items():
        if outcome == "FAILED" and test not in known:
            bad.append(f"FAILED {key} {test}")
        elif outcome == "ignored" and test in was_ok and not deleted(key, test):
            bad.append(f"NOW IGNORED {key} {test}")
        elif outcome == "ignored" and test not in was_ok and test not in before.get("ignored", []):
            print("note: a new test is ignored:", key, test)
for key, before in base.items():
    if key not in new:
        if not deleted(key, "*"):
            bad.append(f"PROGRAM NOT RUN {key}")
        continue
    for test in [*before.get("ok", []), *before.get("ignored", []), *before.get("failed", [])]:
        if test not in new[key]["tests"] and new[key]["sum"] and not deleted(key, test):
            maybe = places.get(test.split("::")[-1])
            bad.append(f"MISSING {key} {test}" + (f" (now {', '.join(maybe)}?)" if maybe else ""))
for key, test in sorted(listed - used):
    print("note: listed as deleted but not missing:", key, test)
print(*bad, sep="\n", end="\n" if bad else "")
total = [sum((v["sum"] or [0, 0, 0])[i] for v in new.values()) for i in range(3)]
print(f"{len(new)} programs: {total[0]} passed, {total[1]} failed, {total[2]} ignored; {len(bad)} problems")
if commit and not bad:
    bins = {key: {name: sorted(t for t, o in v["tests"].items() if o == outcome)
                  for name, outcome in (("ok", "ok"), ("failed", "FAILED"), ("ignored", "ignored"))}
            for key, v in sorted(new.items())}
    summary = {"commit": commit, "bins": len(new), "passed": total[0], "failed": total[1], "ignored": total[2]}
    with open(DATA + "/latest.json", "w") as f:
        json.dump({"summary": summary, "bins": bins}, f, indent=0)
        f.write("\n")
    with open(LISTED, "w") as f:
        f.writelines(l + "\n" for l in lines if l.startswith("#"))
    print("baseline updated")
sys.exit(bool(bad))
