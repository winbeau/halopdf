#!/usr/bin/env python3
"""unify.py [--check]: write crates/build-unify/Cargo.toml.

Cargo picks the features of a dependency from the packages a command selects, so `-p halopdf-engine` and
`-p halopdf-ui-egui` compile different copies of the same dependencies. `build-unify` has no code; it asks for the
features the whole workspace uses, and quiet.py selects it beside every `-p`, so all commands share one copy. That goes for
our own crates too: the interface components are built with what their tests need, or `ui-egui` would build them again.
Run this again when dependencies change. Release builds do not select the package.
"""
from concurrent.futures import ThreadPoolExecutor
import json, os, re, subprocess, sys, tomllib

ROOT = subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True).stdout.strip()
NAME = "halopdf-build-unify"
DIR = f"{ROOT}/crates/build-unify"


def tree(*select):
    """The units a selection builds: {(name, version, "host" or "target"): features}."""
    cmd = ["cargo", "tree", "--offline", "-e", "normal,build,dev", "--prefix", "indent", "-f", "{p}|{f}", *select]
    p = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
    if p.returncode:
        sys.exit(p.stderr)
    found = {}
    host_at, build_section = {}, {}  # by depth: is that package built for the host; are we in its [build-dependencies]
    for raw in p.stdout.splitlines():
        m = re.match(r"^((?:[│ ] {3}|[├└]── )*)(.*)$", raw)
        depth, text = len(m.group(1)) // 4, m.group(2)
        if text.startswith("["):  # a section of the package at this depth
            build_section[depth] = text.startswith("[build")
        elif text:
            name, version, rest, features = re.match(r"^(\S+) v(\S+)(.*?)\|(.*?)(?: \(\*\))?$", text).groups()
            above = depth - 1
            host = host_at.get(above, False) or build_section.get(above, False) or "(proc-macro)" in rest
            host_at[depth], build_section[depth] = host, False
            found.setdefault((name, version, "host" if host else "target"), set()).add(features.strip())
    return found


def write(differs, everything, where, patched):
    """The manifest asking for the workspace's features of every dependency in `differs`."""
    sections = {"target": [], "host": []}
    for name, version, kind in sorted(differs):
        want = {f for fs in everything[name, version, kind] for f in fs.split(",") if f}
        pkg = where[(name, version)]
        spec = f'version = "={version.split("+")[0]}"'
        if pkg["source"] is None and name not in patched:  # patched ones by version: `cargo fmt --all` formats path dependencies
            spec = f'path = "{os.path.relpath(os.path.dirname(pkg["manifest_path"]), DIR)}"'
        elif (pkg["source"] or "").startswith("git+") and name not in patched:
            url, rev = pkg["source"][4:].split("#")
            spec = f'git = "{url.split("?")[0]}", rev = "{rev}"'
        key = f"{name}-{re.sub(r'[^0-9A-Za-z]', '-', version)}"
        sections[kind].append(f'{key} = {{ package = "{name}", {spec}, default-features = false, features = {json.dumps(sorted(want))} }}')
    return f"""# Written by docs/refactor/tools/unify.py; do not edit. No code uses these: they only fix the features that
# development builds compile dependencies with, so that switching crates does not rebuild them.
[package]
name = "{NAME}"
version = "0.0.0"
edition = "2024"
publish = false
license.workspace = true

[lib]
test = false
doctest = false

[lints]
workspace = true

[dependencies]
{chr(10).join(sections["target"])}

[build-dependencies]
{chr(10).join(sections["host"])}
"""


def main():
    os.chdir(ROOT)
    path = DIR + "/Cargo.toml"
    old = open(path).read() if os.path.exists(path) else ""
    if "--check" in sys.argv and not old:
        sys.exit("build-unify is missing: run docs/refactor/tools/unify.py")
    meta = json.loads(subprocess.run(["cargo", "metadata", "--offline", "--format-version", "1"], capture_output=True, text=True).stdout)
    members = [p["name"] for p in meta["packages"] if p["id"] in set(meta["workspace_members"]) and p["name"] != NAME]
    patched = set(tomllib.load(open("Cargo.toml", "rb")).get("patch", {}).get("crates-io", {}))
    where = {(p["name"], p["version"]): p for p in meta["packages"]}
    everything = tree(*[a for m in members for a in ("-p", m)])

    def differing(*also):
        with ThreadPoolExecutor(6) as pool:
            trees = pool.map(lambda m: tree("-p", m, *also), members)
        found = {k for t in trees for k, f in t.items() if f != everything.get(k)}
        return {k for k in found if k in everything}

    if "--check" in sys.argv:
        left = differing("-p", NAME)
        sys.exit(f"build-unify is out of date for {sorted(left)}: run docs/refactor/tools/unify.py" if left else 0)
    os.makedirs(DIR + "/src", exist_ok=True)
    open(path, "w").write(write(set(), {}, {}, set()))
    open(DIR + "/src/lib.rs", "w").write("//! No code: see Cargo.toml.\n")
    open(DIR + "/build.rs", "w").write('fn main() {\n    println!("cargo::rerun-if-changed=build.rs");\n}\n')
    differs, new = set(), differing()
    # What the package adds can pull in further dependencies with fewer features, so repeat until nothing differs.
    while new - differs:
        differs |= new
        open(path, "w").write(write(differs, everything, where, patched))
        new = differing("-p", NAME)
        print(f"{len(differs)} dependencies listed, {len(new)} still differ")
    if new:
        print("not unified:", *sorted(new), sep="\n  ")


main()
