#!/usr/bin/env python3
"""acceptance.py <out-folder> <file or folder>...: walk PDFs through crates/engine/examples/acceptance.rs and tabulate what broke.

Run it through quiet.py. Files run side by side, each in its own process, so a crash or a hang is one line in the table.
A file's password is in a .txt of the same name. The saved files are then opened with PDFKit (dist/acceptance/make/verify,
what Preview uses) and the redacted one is searched with pdftotext. Nothing is written next to the inputs.
Writes report.tsv (file, step, state, ms, details) and prints everything that is not `ok`.
"""
import os, re, subprocess, sys, threading, time
from concurrent.futures import ThreadPoolExecutor

TOP = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))
WALK = os.environ.get("ACCEPTANCE_BIN", TOP + "/target/debug/examples/acceptance")
VERIFY = "/Users/winbeau/Developer/tools/halopdf/dist/acceptance/make/verify"
LIMIT = int(os.environ.get("ACCEPTANCE_TIMEOUT", 240))
quiet_print = threading.Lock()


def run(cmd, limit):
    """Exit code (None: stopped at the limit), output, errors, and the most memory it used in MB."""
    p = subprocess.Popen(["/usr/bin/time", "-l", *cmd], stdout=subprocess.PIPE, stderr=subprocess.PIPE, start_new_session=True)
    try:
        out, err = p.communicate(timeout=limit)
        code = p.returncode
    except subprocess.TimeoutExpired:
        os.killpg(p.pid, 9)
        (out, err), code = p.communicate(), None
    out, err = out.decode(errors="replace"), err.decode(errors="replace")
    peak = re.search(r"(\d+)\s+maximum resident set size", err)
    return code, out, err, int(peak[1]) // 2**20 if peak else 0


def squash(s):
    return re.sub(r"\s+", "", s)


def walk(path, out):
    name = os.path.basename(path)[:-4]
    folder = os.path.join(out, name)
    os.makedirs(folder, exist_ok=True)
    pw = path[:-4] + ".txt"
    password = [open(pw).read().strip()] if os.path.exists(pw) else []
    began = time.time()
    code, text, err, peak = run([WALK, path, folder, *password], LIMIT)
    rows = [l.split("\t", 3) for l in text.splitlines() if l.count("\t") >= 3]
    if not rows or rows[-1][0] != "end":
        last = rows[-1][0] if rows else "nothing"
        why = f"still running after {LIMIT} s" if code is None else f"exit {code}: " + " ".join(l for l in err.splitlines() if "panicked" in l or "overflow" in l or "signal" in l)[:300]
        rows.append(["program", "FAILED", str(int(1000 * (time.time() - began))), f"stopped after step “{last}”, {why}"])
    elif "panicked" in err:
        rows.append(["program", "FAILED", "0", "a panic was caught: " + next(l for l in err.splitlines() if "panicked" in l)])
    rows.append(["memory", "ok", "0", f"{peak} MB at most, file {os.path.getsize(path) // 1024} KB"])
    for saved in ("day", "day-2", "redacted", "filled", "protected"):
        file = f"{folder}/{saved}.pdf"
        if not os.path.exists(file):
            continue
        word = ["开门 open"] if saved == "protected" else password
        t = time.time()
        code, text, _, _ = run([VERIFY, path, file, f"{folder}/{saved}.png", *word], 120)
        rows.append([f"Preview: {saved}", "ok" if code == 0 else "FAILED", str(int(1000 * (time.time() - t))), " ".join(text.split()) or f"exit {code}"])
    secret = f"{folder}/redacted.txt"
    if os.path.exists(secret) and os.path.exists(f"{folder}/redacted.pdf"):
        page, _, words = open(secret).read().partition("\n")
        # Preview's own text for the page, and poppler's: neither may find a line of what was removed.
        found = subprocess.run(["pdftotext", *(["-upw", *password] if password else []), "-f", page, "-l", page, f"{folder}/redacted.pdf", "-"], capture_output=True, text=True, errors="replace").stdout
        left = [w for w in map(squash, words.splitlines()) if len(w) >= 6 and w in squash(found)]
        rows.append(["redacted text, poppler", "FAILED" if left else "ok", "0", "still readable: " + " / ".join(left) if left else ""])
    with quiet_print:
        for r in rows:
            if r[1] != "ok":
                print(f"{name[:40]}\t{r[0]}\t{r[1]}\t{r[3][:400]}", flush=True)
    return [[name, *r] for r in rows]


def main():
    out, inputs = os.path.abspath(sys.argv[1]), []
    for a in sys.argv[2:]:
        inputs += [os.path.join(a, f) for f in sorted(os.listdir(a)) if f.lower().endswith(".pdf")] if os.path.isdir(a) else [a]
    inputs.sort(key=os.path.getsize, reverse=True)
    os.makedirs(out, exist_ok=True)
    began = time.time()
    with ThreadPoolExecutor(int(os.environ.get("RUST_TEST_THREADS", 4))) as pool:
        rows = [r for part in pool.map(lambda p: walk(p, out), inputs) for r in part]
    with open(f"{out}/report.tsv", "w") as f:
        f.writelines("\t".join(r) + "\n" for r in rows)
    states = [r[2] for r in rows]
    print(f"{len(inputs)} files, {len(rows)} steps: {states.count('ok')} ok, {states.count('refused')} refused, {states.count('FAILED')} failed, {time.time() - began:.0f} s. {out}/report.tsv")


if __name__ == "__main__":
    main()
