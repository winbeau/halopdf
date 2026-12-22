#!/usr/bin/env python3
"""snapshot.py [worktree]: save the working tree under refs/safety/<task>.

Works on a copy of the index, so neither the files nor the real index change. New files are included, ignored ones
are not. The task is HALO_TASK, or the branch without its "worktree-" prefix. Each snapshot's parents are HEAD and
the snapshot before it, so earlier ones stay reachable: `git log refs/safety/<task>`. quiet.py calls this before
every build; restore a file with `git show refs/safety/<task>:<path>`.
"""
import os, shutil, subprocess, sys, tempfile


def git(top, *args, env=None, fail=True):
    p = subprocess.run(["git", "-C", top, *args], capture_output=True, text=True, env=env)
    if p.returncode and fail:
        raise RuntimeError(f"git {args[0]}: {p.stderr.strip()}")
    return p.stdout.strip() if not p.returncode else ""


def tree(top):
    """The id of a git tree with the working tree's contents."""
    index = git(top, "rev-parse", "--path-format=absolute", "--git-path", "index")
    with tempfile.TemporaryDirectory() as folder:
        copy = f"{folder}/index"
        if os.path.exists(index):
            shutil.copy2(index, copy)  # keeps the time stamp git compares the files' with
        env = dict(os.environ, GIT_INDEX_FILE=copy)
        git(top, "add", "-A", env=env)
        return git(top, "write-tree", env=env)


def save(top):
    """Save uncommitted work; returns the reference, or None when HEAD or the last snapshot already holds it."""
    now, branch = tree(top), git(top, "branch", "--show-current")
    task = os.environ.get("HALO_TASK") or branch.removeprefix("worktree-") or os.path.basename(top)
    ref = f"refs/safety/{task}"
    last = git(top, "rev-parse", "-q", "--verify", ref, fail=False)
    if now in (git(top, "rev-parse", "HEAD^{tree}"), last and git(top, "rev-parse", f"{last}^{{tree}}")):
        return None
    parents = ["-p", "HEAD", *(["-p", last] if last else [])]
    commit = git(top, "commit-tree", now, *parents, "-m", f"Working tree of {branch or top} before a build")
    git(top, "update-ref", ref, commit)
    return ref


if __name__ == "__main__":
    folder = git(sys.argv[1] if len(sys.argv) > 1 else ".", "rev-parse", "--show-toplevel")
    print(save(folder) or "nothing new to save")
