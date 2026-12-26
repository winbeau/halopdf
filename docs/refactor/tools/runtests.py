"""runtests.py <repo> <cargo-json> <outdir> [jobs]: run every test program and record each test's outcome.

The interface tests (`ui-egui`'s `it`) take as long as all the others together, so they run first, alone, with every
thread quiet.py allows; the others follow, `jobs` at a time, sharing the threads.
Started again with the same <outdir> after a crash or a reboot, it skips what already passed in the same build: the
same program file, run on the same working tree. A test that failed before the restart and passes after it is recorded
as flaky, and compare.py reports it.
"""
import collections, hashlib, json, os, re, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.dont_write_bytecode = True
import snapshot

repo, cargo_json, out = sys.argv[1:4]
jobs = int(sys.argv[4]) if len(sys.argv) > 4 else 2
THREADS = max(1, int(os.environ.get("RUST_TEST_THREADS", "4")))  # quiet.py sets the total
ALONE = "crates/ui-egui::test::it"
TREE = snapshot.tree(repo)
RUST_LIBS = subprocess.run(["rustc", "--print", "target-libdir"], cwd=repo, capture_output=True, text=True).stdout.strip()


def programs():
    found = {}
    for line in open(cargo_json):
        try:
            m = json.loads(line)
        except ValueError:
            continue
        if m.get("reason") == "compiler-artifact" and m.get("executable") and m["profile"]["test"]:
            folder = os.path.dirname(m["manifest_path"])
            key = f"{os.path.relpath(folder, repo)}::{m['target']['kind'][0]}::{m['target']['name']}"
            found[key] = (m["executable"], folder)
    return found


def outcomes(text):
    """Each test's outcome in the output of a test program."""
    r = {}
    for m in re.finditer(r"^test (.+?)(?: - should panic)? \.\.\. (?:.*?)(ok|FAILED|ignored)\b", text, re.M):
        r[m.group(1)] = m.group(2)
    # What another test prints on stderr at the same moment can stand before it on the line.
    for m in re.finditer(r"(?<=\S )test (\S+) \.\.\. (ok|FAILED|ignored)$", text, re.M):
        r.setdefault(m.group(1), m.group(2))
    # What a program that the test starts prints, as LibreOffice does, can stand before it on lines of their own.
    for m in re.finditer(r"^test (\S+) \.\.\. (?!(?:ok|FAILED|ignored)\b).*\n(?:(?!test ).*\n)*?(ok|FAILED|ignored)$", text, re.M):
        r.setdefault(m.group(1), m.group(2))
    failures = re.search(r"\nfailures:\n((?:    \S.*\n)+)\ntest result", text)
    for name in failures.group(1).split("\n") if failures else []:
        if name.strip():
            r[name.strip()] = "FAILED"
    return r


def run(key, exe, folder, threads):
    name = f"{out}/{re.sub(r'[/:]+', '_', key)}"
    build = f"{hashlib.sha256(open(exe, 'rb').read()).hexdigest()} {TREE}"
    try:
        state = json.load(open(name + ".state.json"))
    except (OSError, ValueError):
        state = {}
    if state.get("build") != build:
        state = {"build": build, "tests": {}, "failed": [], "crashes": []}
    elif state.get("record"):
        return state["record"]
    elif os.path.exists(name + ".log"):  # a run of this build that did not finish
        state["tests"] |= outcomes(open(name + ".log", errors="replace").read())
        state["failed"] = sorted({*state["failed"], *(t for t, o in state["tests"].items() if o == "FAILED")})
        os.replace(name + ".log", name + ".before-restart.log")
    json.dump(state, open(name + ".state.json", "w"))
    passed = [t for t, o in state["tests"].items() if o == "ok"]
    env = dict(os.environ, CARGO_MANIFEST_DIR=folder, RUST_BACKTRACE="0", CARGO=os.path.expanduser("~/.cargo/bin/cargo"))
    env["PATH"] = os.path.dirname(os.path.dirname(exe)) + ":" + env["PATH"]
    env["DYLD_FALLBACK_LIBRARY_PATH"] = RUST_LIBS  # the tests of a macro crate load the compiler's libraries
    skip = ["--exact", *(a for t in passed for a in ("--skip", t))] if passed else []
    began = time.time()
    with open(name + ".log", "w") as f:
        try:
            rc = subprocess.run([exe, "--test-threads", str(threads), *skip], cwd=folder, env=env, stdout=f,
                                stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, timeout=1500).returncode
        except subprocess.TimeoutExpired:
            rc = "timeout"
    text = open(name + ".log", errors="replace").read()
    now = outcomes(text)
    m = re.search(r"test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored", text)
    tests = {t: "ok" for t in passed} | now
    count = collections.Counter(tests.values())
    record = dict(rc=rc, secs=round(time.time() - began, 1), tests=tests, sum=None, resumed=len(passed),
                  flaky=[t for t in state["failed"] if tests.get(t) == "ok"], crashes=state["crashes"])
    if m:
        record["sum"] = [int(m[1]) + len(passed), int(m[2]), int(m[3])]
        record["unread"] = sum(record["sum"]) - sum(count.values())  # results the patterns above did not find
    if rc == 0 and m:
        state["record"] = record
    elif not m:
        state["crashes"].append(rc)
    json.dump(state, open(name + ".state.json", "w"))
    return record


os.makedirs(out, exist_ok=True)
found, results = programs(), {}


def keep(key, record):
    results[key] = record
    json.dump(results, open(out + "/results.json", "w"))


if ALONE in found:
    keep(ALONE, run(ALONE, *found.pop(ALONE), THREADS))
with ThreadPoolExecutor(jobs) as pool:
    order = sorted(found, key=lambda k: -os.path.getsize(found[k][0]))
    for key, record in zip(order, pool.map(lambda k: run(k, *found[k], max(1, THREADS // jobs)), order)):
        keep(key, record)
total = [sum((v["sum"] or [0, 0, 0])[i] for v in results.values()) for i in range(3)]
with open(out + "/summary.txt", "w") as f:
    print("binaries", len(results), "passed", total[0], "failed", total[1], "ignored", total[2], file=f)
    for key, v in results.items():
        if v["rc"] != 0:
            print("RC", v["rc"], key, v["sum"], [t for t, o in v["tests"].items() if o == "FAILED"], file=f)
        if v["resumed"]:
            print("resumed", key, v["resumed"], "tests had passed before the restart", file=f)
    print("slowest", sorted(((v["secs"], k) for k, v in results.items()), reverse=True)[:8], file=f)
