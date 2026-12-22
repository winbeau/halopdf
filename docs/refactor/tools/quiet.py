#!/usr/bin/env python3
"""quiet.py <command...>: run cargo or a test run without taking over the machine.

All worktrees share two queues: one build at a time, and one test run at a time. `cargo test` is split: it compiles in the build queue, then runs in the test queue.
Builds use 4 jobs, one per core when nobody has touched the computer for five minutes, and 2 while a cargo of another project
is running; test runs use as many threads, but only 4 beside a full-speed build. A build does not start when it could leave less than 8 GB of free disk.
A worktree without build output starts from a copy-on-write clone of the main checkout's, so dependencies are not
rebuilt.
Commands that compile nothing, such as `cargo fmt`, do not queue. Fonts, models and translations are not in git: the script points at the main checkout's.
"""
import fcntl, os, re, shutil, subprocess, sys, time

TREE = "/Users/winbeau/Developer/tools/halopdf"
OWN = ("crates/", "apps/", "xtask/")
FULL = str(os.cpu_count())  # jobs while nobody uses the computer
FLOOR = 8e9  # bytes of free disk a build must leave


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


def building():
    """Whether another build holds the build queue (then a test run takes only 4 threads beside its 8 jobs)."""
    with open(f"/tmp/halopdf-build-{os.getuid()}.lock", "w") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            return False
        except OSError:
            return True


def prune():
    """Delete incremental data no build used for three hours, or for 15 minutes when less than 20 GB is free: `check`,
    `clippy` and `test` each keep their own, about 1 GB each for ui-egui, and old copies would fill the disk. A pruned
    crate just builds once without it."""
    top = out("git", "rev-parse", "--show-toplevel").strip()
    inc = f"{top}/target/debug/incremental"
    idle = 3 * 3600 if shutil.disk_usage(TREE).free > 20e9 else 15 * 60
    if top and os.path.isdir(inc):
        for name in os.listdir(inc):
            path = f"{inc}/{name}"
            if os.path.isdir(path) and time.time() - os.path.getmtime(path) > idle:
                shutil.rmtree(path, ignore_errors=True)


def seed():
    """Give a worktree without build output a clone of the main checkout's. Timestamps are kept, and each file outside
    our own crates that is the same as in the main checkout gets its timestamp, so cargo reuses what the main checkout
    built for it; our own crates always build again, since tests embed the path of the crate they were built from."""
    top = out("git", "rev-parse", "--show-toplevel").strip()
    if not top or top == TREE or os.path.exists(top + "/target/debug") or not os.path.isdir(TREE + "/target/debug"):
        return
    os.makedirs(top + "/target", exist_ok=True)
    subprocess.run(["cp", "-cpR", TREE + "/target/debug", top + "/target/debug"])

    def blobs(tree):
        listed = out("git", "-C", tree, "ls-files", "-s", "-z").split("\0")
        dirty = set(out("git", "-C", tree, "diff", "--name-only", "-z", "HEAD").split("\0"))
        return {line.split("\t", 1)[1]: line.split()[1] for line in listed if "\t" in line and line.split("\t", 1)[1] not in dirty}

    ours, theirs = blobs(top), blobs(TREE)
    for path, blob in ours.items():
        if theirs.get(path) == blob and not path.startswith(OWN):
            try:
                st = os.stat(f"{TREE}/{path}")
                os.utime(f"{top}/{path}", ns=(st.st_atime_ns, st.st_mtime_ns))
            except OSError:
                pass


QUEUE = f"/tmp/halopdf-queue-{os.getuid()}"
LOW = TREE + "/dist/queue-low.txt"  # worktree paths (one per line) whose builds wait for the main line


def low_priority():
    """Whether this worktree's builds and tests yield to the main line (listed in dist/queue-low.txt, or HALO_LOW=1)."""
    if os.environ.get("HALO_LOW") == "1":
        return True
    top = out("git", "rev-parse", "--show-toplevel").strip()
    try:
        listed = [l.strip() for l in open(LOW) if l.strip() and not l.startswith("#")]
    except OSError:
        return False
    return bool(top) and any(top == l or top.startswith(l.rstrip("/") + "/") for l in listed)


def main_line_waiting(slot):
    """Whether a main-line command is waiting for `slot` (its ticket names a live process)."""
    for name in os.listdir(QUEUE) if os.path.isdir(QUEUE) else []:
        pid, _, waiting = name.partition(".")
        if waiting == slot and pid.isdigit():
            try:
                os.kill(int(pid), 0)
                return True
            except OSError:
                os.remove(f"{QUEUE}/{name}")
    return False


def take(lock, slot):
    """Wait for the slot. Main-line commands leave a ticket while they wait; a low-priority command that gets the
    slot while a ticket is there gives it back and tries again a few seconds later."""
    if not low_priority():
        os.makedirs(QUEUE, exist_ok=True)
        ticket = f"{QUEUE}/{os.getpid()}.{slot}"
        open(ticket, "w").close()
        try:
            fcntl.flock(lock, fcntl.LOCK_EX)
        finally:
            os.remove(ticket)
        return
    while True:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if not main_line_waiting(slot):
            return
        fcntl.flock(lock, fcntl.LOCK_UN)
        time.sleep(3)


def run(slot, cmd):
    began = time.time()
    with open(f"/tmp/halopdf-{slot}-{os.getuid()}.lock", "w") as lock:
        take(lock, slot)
        waited, began = time.time() - began, time.time()
        present = not away()
        if slot == "build":
            seed()
            prune()
            free = shutil.disk_usage(TREE).free
            if free < FLOOR + 2e9:
                print(f"quiet: only {free / 1e9:.1f} GB free; a build needs {FLOOR / 1e9 + 2:.0f} GB, so that {FLOOR / 1e9:.0f} GB stay "
                      "free. Remove your own build output first (look before deleting).", file=sys.stderr)
                return 75
        busy = foreign_cargo()
        jobs = "2" if busy else "4" if present else FULL
        threads = "4" if slot == "test" and jobs == FULL and building() else jobs
        env = dict(os.environ, HALO_QUIET="1", CARGO_BUILD_JOBS=jobs, RUST_TEST_THREADS=threads,
                   CARGO_PROFILE_DEV_DEBUG="0", CARGO_PROFILE_TEST_DEBUG="0",
                   CRAFT_FONTS_DIR=TREE + "/craft-fonts", HALOPDF_MODELS=TREE + "/assets/models",
                   CRAFT_I18N_DIR=os.path.dirname(TREE) + "/craft-i18n")
        env.pop("CARGO_INCREMENTAL", None)  # Cargo.toml decides: our crates incremental, dependencies not
        rc = subprocess.run(["nice", "-n", "10", *cmd], env=env).returncode
    print(f"quiet: {slot}, waited {waited:.0f}s, ran {time.time() - began:.0f}s, jobs {jobs}", file=sys.stderr)
    return rc


def unified(cmd):
    """A development build of chosen crates also selects build-unify, so that all of them compile the dependencies with
    the same features and share one copy (unify.py). Release builds and `cargo run` stay as they are."""
    end = cmd.index("--") if "--" in cmd else len(cmd)
    ours = cmd[:end]
    if (ours[0] != "cargo" or ours[1] not in {"check", "clippy", "build", "test"}
            or not any(a in ("-p", "--package") or a.startswith("--package=") for a in ours)
            or any(a in ("--release", "-r", "--manifest-path") or a.startswith("--profile") for a in ours)
            or not os.path.exists(out("git", "rev-parse", "--show-toplevel").strip() + "/crates/build-unify/Cargo.toml")):
        return cmd
    return [*ours, "-p", "halopdf-build-unify", *cmd[end:]]


cmd = sys.argv[1:]
LIGHT = {"fmt", "tree", "metadata", "fetch", "--version"}
if os.environ.get("HALO_QUIET") or (cmd[0] == "cargo" and cmd[1] in LIGHT):
    os.execvp(cmd[0], cmd)
cmd = unified(cmd)
if cmd[:2] == ["cargo", "test"] and "--no-run" not in cmd:
    build = cmd[: cmd.index("--")] if "--" in cmd else cmd
    sys.exit(run("build", [*build, "--no-run"]) or run("test", cmd))
sys.exit(run("build" if cmd[0] == "cargo" else "test", cmd))
