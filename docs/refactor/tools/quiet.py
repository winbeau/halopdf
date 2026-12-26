#!/usr/bin/env python3
"""quiet.py <command...>: run cargo or a test run without taking over the machine.

All worktrees share two queues: two builds at a time, and one test run at a time, each in the order of arrival. `cargo test` is split: it compiles in the build queue, then runs in the test queue.
The heavy work belongs to the time when nobody has touched the computer for five minutes: then two builds share all
cores and a test run gets one thread per core, 6 beside one build and 4 beside two. While somebody uses the computer,
one build runs at a time with 4 jobs, on the efficiency cores only (macOS background priority; it moves to all cores
when they leave and back when they return), a test run gets 3 threads, and whole rounds (runtests.py, acceptance.py,
scan-quality without --only) wait until they are away. HALO_NOW=1 starts a round at once. While dist/full-speed.txt
exists (the user said not to wait; it counts for a day), everything but measurements runs as if they were away. With a cargo of another
project beside it a build has 2 jobs. A build does not start when it could leave less than 8 GB of free disk.
A worktree without build output starts from a copy-on-write clone of the main checkout's, so dependencies are not
rebuilt.
Before each build the working tree is saved under refs/safety/<task> (snapshot.py).
Long tasks start only when nobody has touched the computer for five minutes and no other command is waiting: release
builds, a worktree's first build, and measurements (set HALO_LONG=1 for those: they hold both queues while they run).
When the user says not to wait, HALO_NOW=1, or a line with the worktree's path in dist/build-now.txt, lets a first build
inside it take its turn like any other. Release builds need HALO_NOW=1; measurements always wait.
A shell line (`sh -c`) that calls cargo queues as a build. Commands that compile nothing, such as `cargo fmt`, do not queue. Fonts, models and translations are not in git: the script points at the main checkout's.
"""
import fcntl, os, re, shutil, subprocess, sys, threading, time

sys.dont_write_bytecode = True
TREE = "/Users/winbeau/Developer/tools/halopdf"
MAIN = TREE + "/docs/refactor/tools/quiet.py"
if os.path.realpath(__file__) != MAIN and os.path.isfile(MAIN):
    os.execv(sys.executable, [sys.executable, MAIN, *sys.argv[1:]])  # one queue, so one version of its rules
import snapshot

OWN = ("crates/", "apps/", "xtask/")
FULL = os.cpu_count()  # jobs while nobody uses the computer
BUILDS = 2  # builds at a time
SWITCH = TREE + "/dist/full-speed.txt"  # there while the user lets heavy work run although they use the computer
FLOOR = 8e9  # bytes of free disk a build must leave
ROOMY = 20e9  # with less free, no incremental data is kept: about 1 GB for each way ui-egui is built, in each worktree


def out(*a):
    return subprocess.run(a, capture_output=True, text=True).stdout


def away():
    m = re.search(r'"HIDIdleTime" = (\d+)', out("ioreg", "-c", "IOHIDSystem", "-d", "4"))
    return bool(m) and int(m.group(1)) > 300e9


def all_cores():
    """Whether heavy work may run now: nobody uses the computer, or the user said within the last day not to wait."""
    try:
        if time.time() - os.path.getmtime(SWITCH) < 86400:
            return True
    except OSError:
        pass
    return away()


def foreign_cargo():
    for pid in out("pgrep", "-x", "cargo").split():
        cwd = [l[1:] for l in out("lsof", "-a", "-p", pid, "-d", "cwd", "-Fn").splitlines() if l.startswith("n")]
        if cwd and not cwd[0].startswith(TREE):
            return True
    return False


def lock_files(slot):
    """The lock files of a queue, one for each command that may run at a time."""
    names = [slot, *(f"{slot}{n}" for n in range(2, BUILDS + 1))] if slot == "build" else [slot]
    return [f"/tmp/halopdf-{name}-{os.getuid()}.lock" for name in names]


def held(path):
    with open(path, "w") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            return False
        except OSError:
            return True


def building():
    """How many builds are running."""
    return sum(map(held, lock_files("build")))


def workers(slot, present):
    """How many jobs a build takes, or threads a test run, beside what else is running."""
    others = building() - (slot == "build")
    if foreign_cargo():
        return 2
    if slot == "build":
        return 4 if present else FULL if others <= 0 else FULL // 2
    return 3 if present else {0: FULL, 1: 6}.get(others, 4)


def prune():
    """Delete incremental data no build used for three hours, or for two minutes when the disk isn't roomy: `check`,
    `clippy` and `test` each keep their own, about 1 GB each for ui-egui, and old copies would fill the disk. A pruned
    crate just builds once without it."""
    top = out("git", "rev-parse", "--show-toplevel").strip()
    inc = f"{top}/target/debug/incremental"
    idle = 3 * 3600 if shutil.disk_usage(TREE).free > ROOMY else 2 * 60
    if top and os.path.isdir(inc):
        for name in os.listdir(inc):
            path = f"{inc}/{name}"
            if os.path.isdir(path) and time.time() - os.path.getmtime(path) > idle:
                shutil.rmtree(path, ignore_errors=True)


def seed():
    """Give a worktree without build output a clone of the main checkout's. Timestamps are kept, and each file outside
    our own crates that is the same as in the main checkout gets its timestamp, so cargo reuses what the main checkout
    built for it. A file that differs gets the current time: with an older one, cargo would take the main checkout's
    build of the other version for this one. Our own crates are left out and build again: most of them differ, and tests
    embed the path of the crate they were built from."""
    top = out("git", "rev-parse", "--show-toplevel").strip()
    if not top or top == TREE or os.path.exists(top + "/target/debug") or not os.path.isdir(TREE + "/target/debug"):
        return
    os.makedirs(top + "/target", exist_ok=True)
    fresh = f"{top}/target/debug.new"
    subprocess.run(["cp", "-cpR", TREE + "/target/debug", fresh])
    # What the main checkout built of our own crates is of its version of them, and newer than files changed here before.
    for name in os.listdir(fresh + "/build") if os.path.isdir(fresh + "/build") else []:
        if name.startswith("halopdf") or name == "xtask":
            shutil.rmtree(f"{fresh}/build/{name}", ignore_errors=True)
    for name in ("examples", "incremental"):
        shutil.rmtree(f"{fresh}/{name}", ignore_errors=True)
    os.rename(fresh, top + "/target/debug")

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


def tickets(*kinds):
    """The live commands that wait with a ticket of one of these kinds, the first to come first."""
    out = []
    for name in os.listdir(QUEUE) if os.path.isdir(QUEUE) else []:
        pid, _, kind = name.partition(".")
        if kind not in kinds or not pid.isdigit():
            continue
        try:
            came = os.path.getmtime(f"{QUEUE}/{name}")
            os.kill(int(pid), 0)
            out.append((came, name))
        except FileNotFoundError:
            pass
        except OSError:
            os.remove(f"{QUEUE}/{name}")
    return [name for _, name in sorted(out)]


def take(slot):
    """Wait for a place in the queue, with a ticket that says so, and return the lock that holds it. A low-priority command
    goes after all others that wait."""
    low = low_priority()
    os.makedirs(QUEUE, exist_ok=True)
    name = f"{os.getpid()}.{slot}{'-low' if low else ''}"
    open(f"{QUEUE}/{name}", "w").close()
    try:
        while True:
            if (tickets(slot) + (tickets(f"{slot}-low") if low else []))[:1] == [name]:
                one = slot == "build" and not all_cores()  # at a time, while somebody uses the computer
                for path in [] if one and building() else lock_files(slot):
                    lock = open(path, "w")
                    try:
                        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                        return lock
                    except OSError:
                        lock.close()
            time.sleep(1)
    finally:
        os.remove(f"{QUEUE}/{name}")


def take_when_away(locks):
    """Wait until nobody uses the computer, no other command is waiting and all these locks are free."""
    print("quiet: a long task; it starts when nobody has used the computer for 5 minutes and nothing else is queued",
          file=sys.stderr, flush=True)
    while True:
        if (away() if MEASURE else all_cores()) and not tickets("build", "test", "build-low", "test-low"):
            try:
                for lock in locks:
                    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                return
            except OSError:
                for lock in locks:
                    fcntl.flock(lock, fcntl.LOCK_UN)
        time.sleep(15)


def take_round(slot):
    """A place in the queue for a whole round of tests, taken only while nobody uses the computer."""
    print("quiet: a whole round; it starts when nobody has used the computer for 5 minutes", file=sys.stderr, flush=True)
    while True:
        while not all_cores():
            time.sleep(15)
        lock = take(slot)
        if all_cores():
            return lock
        lock.close()


def whole_round(cmd):
    """Whether the command goes through all tests, all acceptance files or all scan samples."""
    names = {os.path.basename(a) for a in cmd}
    return bool(names & {"runtests.py", "acceptance.py"}) or "scan-quality" in names and "--only" not in names


def descendants(pid):
    """The process and all that it started, parents first."""
    children = {}
    for line in out("ps", "-axo", "pid=,ppid=").splitlines():
        child, parent = line.split()
        children.setdefault(parent, []).append(child)
    found = [str(pid)]
    for p in found:
        found += children.get(p, [])
    return found


def yield_to_user(pid, over):
    """While somebody uses the computer, keep a build on the efficiency cores; give it all cores when they leave."""
    behind = False
    while True:
        want = not all_cores()
        if want or behind:  # again each time: what was started in between by a process not yet moved
            for p in descendants(pid):
                subprocess.run(["taskpolicy", "-b" if want else "-B", "-p", p], capture_output=True)
        behind = want
        if over.wait(10):
            return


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
    locks = []
    try:
        if MEASURE:
            locks = [open(path, "w") for name in ("build", "test") for path in lock_files(name)]
            take_when_away(locks)
        elif long_task(slot, cmd):
            locks = [open(lock_files(slot)[0], "w")]
            take_when_away(locks)
        elif slot == "test" and whole_round(cmd) and os.environ.get("HALO_NOW") != "1":
            locks = [take_round(slot)]
        else:
            locks = [take(slot)]
        waited, began = time.time() - began, time.time()
        present = not all_cores()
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
        jobs = str(FULL if MEASURE else workers(slot, present))
        env = dict(os.environ, HALO_QUIET="1", CARGO_BUILD_JOBS=jobs, RUST_TEST_THREADS=jobs,
                   CARGO_PROFILE_DEV_DEBUG="0", CARGO_PROFILE_TEST_DEBUG="0",
                   CRAFT_FONTS_DIR=TREE + "/craft-fonts", HALOPDF_MODELS=TREE + "/assets/models",
                   CRAFT_I18N_DIR=os.path.dirname(TREE) + "/craft-i18n")
        env.pop("CARGO_INCREMENTAL", None)  # Cargo.toml decides: our crates incremental, dependencies not
        if shutil.disk_usage(TREE).free < ROOMY:
            env["CARGO_INCREMENTAL"] = "0"
        job, over = subprocess.Popen(["nice", "-n", "10", *cmd], env=env), threading.Event()
        if slot == "build" and not MEASURE:
            threading.Thread(target=yield_to_user, args=(job.pid, over), daemon=True).start()
        try:
            rc = job.wait()
        except KeyboardInterrupt:
            rc = job.wait()
        finally:
            over.set()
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


def tests_only(cmd):
    """While the disk isn't roomy, `cargo test -p` of whole packages leaves out the examples it would also build: ui-egui
    has six of 300 MB each. `--tests` still runs the unit tests and all of tests/; the documentation's run in full runs."""
    end = cmd.index("--") if "--" in cmd else len(cmd)
    ours = cmd[:end]
    chosen = ("--lib", "--bin", "--test", "--example", "--bench", "--doc", "--all-targets", "--workspace", "--all")
    if ours[:2] != ["cargo", "test"] or any(a.split("=")[0].startswith(chosen) for a in ours) or shutil.disk_usage(TREE).free >= ROOMY:
        return cmd
    print("quiet: little disk space, so --tests: no examples, no documentation tests", file=sys.stderr)
    return [*ours, "--tests", *cmd[end:]]


cmd = sys.argv[1:]
LIGHT = {"fmt", "tree", "metadata", "fetch", "--version"}
if os.environ.get("HALO_QUIET") or (cmd[0] == "cargo" and cmd[1] in LIGHT):
    os.execvp(cmd[0], cmd)
cmd = tests_only(unified(cmd))
if cmd[:2] == ["cargo", "test"] and "--no-run" not in cmd:
    build = cmd[: cmd.index("--")] if "--" in cmd else cmd
    sys.exit(run("build", [*build, "--no-run"]) or run("test", cmd))
sys.exit(run("build" if compiles(cmd) else "test", cmd))
