#!/usr/bin/env python3
"""quiet.py <command...>: run cargo or a test run without taking over the machine.

All worktrees share two queues: one build at a time, and one test run at a time. `cargo test` is split: it compiles in the build queue, then runs in the test queue.
Builds use 4 jobs, one per core when nobody has touched the computer for five minutes, and 2 while a cargo of another project
is running; test runs use as many threads, but only 4 beside a full-speed build. A build does not start when it could leave less than 8 GB of free disk.
A worktree without build output starts from a copy-on-write clone of the main checkout's, so dependencies are not
rebuilt.
Before each build the working tree is saved under refs/safety/<task> (snapshot.py).
Long tasks start only when nobody has touched the computer for five minutes and no other command is waiting: release
builds, a worktree's first build, and measurements (set HALO_LONG=1 for those: they hold both queues while they run).
When the user says not to wait, HALO_NOW=1, or a line with the worktree's path in dist/build-now.txt, lets a first build
inside it take its turn like any other. Release builds need HALO_NOW=1; measurements always wait.
A shell line (`sh -c`) that calls cargo queues as a build. Commands that compile nothing, such as `cargo fmt`, do not queue. Fonts, models and translations are not in git: the script points at the main checkout's.
"""
import fcntl, os, re, shutil, subprocess, sys, time

sys.dont_write_bytecode = True
import snapshot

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
    built for it. A file that differs gets the current time: with an older one, cargo would take the main checkout's
    build of the other version for this one. Our own crates always build again, since tests embed the path of the crate
    they were built from."""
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
    for path in out("git", "-C", top, "ls-files", "-z").split("\0"):
        if path and not path.startswith(OWN):
            try:
                if path in ours and theirs.get(path) == ours[path]:
                    st = os.stat(f"{TREE}/{path}")
                    os.utime(f"{top}/{path}", ns=(st.st_atime_ns, st.st_mtime_ns))
                else:
                    os.utime(f"{top}/{path}")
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


def build_now(top):
    """Whether the user said not to wait with first builds in this folder (a worktree in dist/build-now.txt, or inside one)."""
    try:
        listed = [l.strip().rstrip("/") for l in open(TREE + "/dist/build-now.txt") if l.strip() and not l.startswith("#")]
    except OSError:
        return False
    return any(top == l or top.startswith(l + "/") for l in listed)


def waiting(*kinds):
    """Whether a live command waits with a ticket of one of these kinds."""
    for name in os.listdir(QUEUE) if os.path.isdir(QUEUE) else []:
        pid, _, kind = name.partition(".")
        if kind in kinds and pid.isdigit():
            try:
                os.kill(int(pid), 0)
                return True
            except OSError:
                os.remove(f"{QUEUE}/{name}")
    return False


def take(lock, slot):
    """Wait for the slot, with a ticket that says so. A low-priority command that gets the slot while a main-line
    command waits gives it back and tries again a few seconds later."""
    low = low_priority()
    os.makedirs(QUEUE, exist_ok=True)
    ticket = f"{QUEUE}/{os.getpid()}.{slot}{'-low' if low else ''}"
    open(ticket, "w").close()
    try:
        while True:
            fcntl.flock(lock, fcntl.LOCK_EX)
            if not low or not waiting(slot):
                return
            fcntl.flock(lock, fcntl.LOCK_UN)
            time.sleep(3)
    finally:
        os.remove(ticket)


def take_when_away(locks):
    """Wait until nobody uses the computer, no other command is waiting and all these slots are free."""
    print("quiet: a long task; it starts when nobody has used the computer for 5 minutes and nothing else is queued",
          file=sys.stderr, flush=True)
    while True:
        if away() and not waiting("build", "test", "build-low", "test-low"):
            try:
                for lock in locks:
                    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                return
            except OSError:
                for lock in locks:
                    fcntl.flock(lock, fcntl.LOCK_UN)
        time.sleep(15)


MEASURE = os.environ.get("HALO_LONG") == "1"


def long_task(slot, cmd):
    ours = cmd[: cmd.index("--")] if "--" in cmd else cmd
    release = any(a in ("--release", "-r", "bench") or re.fullmatch(r"--profile=(release|bench)", a) for a in ours[1:])
    release |= any(a == "--profile" and b in ("release", "bench") for a, b in zip(ours, ours[1:]))
    top = out("git", "rev-parse", "--show-toplevel").strip()
    first = bool(top) and not os.path.isdir(top + "/target/debug") and not build_now(top)
    return MEASURE or slot == "build" and (release or first) and os.environ.get("HALO_NOW") != "1"


def save_work():
    """A failure to save is reported and does not stop the build."""
    try:
        ref = snapshot.save(out("git", "rev-parse", "--show-toplevel").strip())
        if ref:
            print(f"quiet: uncommitted work saved in {ref}", file=sys.stderr)
    except (RuntimeError, OSError) as e:
        print(f"quiet: could not save the uncommitted work: {e}", file=sys.stderr)


def run(slot, cmd):
    began = time.time()
    if slot == "build":
        save_work()
    slots = ("build", "test") if MEASURE else (slot,)
    locks = [open(f"/tmp/halopdf-{name}-{os.getuid()}.lock", "w") for name in slots]
    try:
        if long_task(slot, cmd):
            take_when_away(locks)
        else:
            take(locks[0], slot)
        waited, began = time.time() - began, time.time()
        present = not away()
        if slot == "build":
            if waited > 60:
                save_work()  # what is compiled now, after the wait
            seed()
            prune()
            free = shutil.disk_usage(TREE).free
            if free < FLOOR + 2e9:
                print(f"quiet: only {free / 1e9:.1f} GB free; a build needs {FLOOR / 1e9 + 2:.0f} GB, so that {FLOOR / 1e9:.0f} GB stay "
                      "free. Remove your own build output first (look before deleting).", file=sys.stderr)
                return 75
        busy = foreign_cargo()
        jobs = "2" if busy else "4" if present else FULL
        threads = "4" if slot == "test" and jobs == FULL and not MEASURE and building() else jobs
        env = dict(os.environ, HALO_QUIET="1", CARGO_BUILD_JOBS=jobs, RUST_TEST_THREADS=threads,
                   CARGO_PROFILE_DEV_DEBUG="0", CARGO_PROFILE_TEST_DEBUG="0",
                   CRAFT_FONTS_DIR=TREE + "/craft-fonts", HALOPDF_MODELS=TREE + "/assets/models",
                   CRAFT_I18N_DIR=os.path.dirname(TREE) + "/craft-i18n")
        env.pop("CARGO_INCREMENTAL", None)  # Cargo.toml decides: our crates incremental, dependencies not
        rc = subprocess.run(["nice", "-n", "10", *cmd], env=env).returncode
    finally:
        for lock in locks:
            lock.close()
    print(f"quiet: {slot}, waited {waited:.0f}s, ran {time.time() - began:.0f}s, jobs {jobs}", file=sys.stderr)
    return rc


def compiles(cmd):
    """Whether the command belongs in the build queue: cargo itself, or a shell line that calls it."""
    shell = os.path.basename(cmd[0]) in ("sh", "bash", "zsh") and "-c" in cmd
    return cmd[0] == "cargo" or shell and bool(re.search(r"\bcargo\s+(\+\S+\s+)?(b|build|c|check|clippy|t|test|r|run|bench|install)\b", " ".join(cmd)))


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
sys.exit(run("build" if compiles(cmd) else "test", cmd))
