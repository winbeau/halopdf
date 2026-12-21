#!/usr/bin/env python3
"""quiet.py <command...>: run cargo or a test run without taking over the machine.

All worktrees share two queues: one build at a time, and one test run at a time. While somebody is
using the computer there is a single queue, at background priority, which macOS keeps on the
efficiency cores. `cargo test` is split: it compiles in the build queue, then runs in the test queue.
Builds use 4 jobs, or 2 while a cargo of another project is running; tests use 6 threads when nobody
is at the computer. A worktree without a target
directory starts from a copy-on-write clone of the main checkout's, so dependencies are not rebuilt.
Commands that compile nothing, such as `cargo fmt`, do not queue. Fonts, models and translations are not in git: the script points at the main checkout's.
"""
import fcntl, os, re, subprocess, sys, time

TREE = "/Users/winbeau/Developer/tools/halopdf"


def out(*a):
    return subprocess.run(a, capture_output=True, text=True).stdout


def away():
    m = re.search(r'"HIDIdleTime" = (\d+)', out("ioreg", "-c", "IOHIDSystem", "-d", "4"))
    return bool(m) and int(m.group(1)) > 300e9


def foreign_cargo():
    for pid in out("pgrep", "-x", "cargo").split():
        cwd = [l[1:] for l in out("lsof", "-a", "-p", pid, "-d", "cwd", "-Fn").splitlines() if l.startswith("n")]
        if cwd and not cwd[0].startswith(TREE):
            return True
    return False


def seed():
    top = out("git", "rev-parse", "--show-toplevel").strip()
    if top and top != TREE and not os.path.exists(top + "/target") and os.path.isdir(TREE + "/target/debug"):
        subprocess.run(["cp", "-cR", TREE + "/target", top + "/target"])


def run(slot, cmd):
    present = not away()
    began = time.time()
    with open(f"/tmp/halopdf-{'build' if present else slot}-{os.getuid()}.lock", "w") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        waited, began = time.time() - began, time.time()
        present = not away()
        if slot == "build":
            seed()
        busy = foreign_cargo()
        jobs = "2" if busy else "4"
        threads = jobs if present or busy else "6"
        env = dict(os.environ, HALO_QUIET="1", CARGO_BUILD_JOBS=jobs, RUST_TEST_THREADS=threads, CARGO_INCREMENTAL="0",
                   CARGO_PROFILE_DEV_DEBUG="0", CARGO_PROFILE_TEST_DEBUG="0",
                   CRAFT_FONTS_DIR=TREE + "/craft-fonts", HALOPDF_MODELS=TREE + "/assets/models",
                   CRAFT_I18N_DIR=os.path.dirname(TREE) + "/craft-i18n")
        rc = subprocess.run((["taskpolicy", "-b"] if present else []) + ["nice", "-n", "10", *cmd], env=env).returncode
    print(f"quiet: {slot}, waited {waited:.0f}s, ran {time.time() - began:.0f}s, jobs {jobs}{', background' if present else ''}", file=sys.stderr)
    return rc


cmd = sys.argv[1:]
LIGHT = {"fmt", "tree", "metadata", "fetch", "--version"}
if os.environ.get("HALO_QUIET") or (cmd[0] == "cargo" and cmd[1] in LIGHT):
    os.execvp(cmd[0], cmd)
if cmd[:2] == ["cargo", "test"] and "--no-run" not in cmd:
    build = cmd[: cmd.index("--")] if "--" in cmd else cmd
    sys.exit(run("build", [*build, "--no-run"]) or run("test", cmd))
sys.exit(run("build" if cmd[0] == "cargo" else "test", cmd))
