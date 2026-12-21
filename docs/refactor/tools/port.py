"""port.py <old-repo> <base-commit> <target-tree> [<commit>]: bring work from the PdfCraft checkout here.

Takes the changes since <base-commit> (up to <commit>, or the working tree with its untracked files),
applies the HaloPDF names to paths and contents, and applies them to <target-tree> with a 3-way merge.
The old checkout is only read. Generated and machine-written files are left out: regenerate them.
"""
import os, re, subprocess, sys

old, base, target = sys.argv[1:4]
commit = sys.argv[4] if len(sys.argv) > 4 else None
SKIP = re.compile(r"^(Cargo\.lock|ATTRIBUTION\.md|crates/ocr/examples/|vendor/)")
KEEP = re.compile(r"PdfCraftImageCrop|sRGB \(PdfCraft\)|(?:https://)?(?:github\.com/)?storytold/pdfcraft[^\s)\"'<>\]]*|PdfCraft contributors")
NAMES = [("ai.storyteller.pdfcraft", "io.github.winbeau.halopdf"), ("PdfCraftApp", "HaloPdfApp"), ("PdfCraftSettings", "HaloPdfSettings"),
         ("PdfCraft", "HaloPDF"), ("PDFCRAFT", "HALOPDF"), ("Pdfcraft", "Halopdf"), ("pdfcraft", "halopdf")]


def git(where, *a, **k):
    return subprocess.run(["git", "--no-optional-locks", "-C", where, *a], capture_output=True, **k)


def rename(text):
    held = []
    text = KEEP.sub(lambda m: (held.append(m.group(0)), "\0%d\0" % (len(held) - 1))[1], text)
    for a, b in NAMES:
        text = text.replace(a, b)
    return re.sub("\0(\\d+)\0", lambda m: held[int(m.group(1))], text)


def show(rev, path):
    r = git(old, "show", f"{rev}:{path}")
    return r.stdout if r.returncode == 0 else None


changed = git(old, "diff", "--name-only", "-z", base, *([commit] if commit else []), text=True).stdout.split("\0")[:-1]
if not commit:
    changed += git(old, "ls-files", "-o", "--exclude-standard", "-z", text=True).stdout.split("\0")[:-1]
bad = 0
for path in sorted(set(changed)):
    if SKIP.match(path):
        print("skip    ", path)
        continue
    before = show(base, path)
    if commit:
        after = show(commit, path)
    else:
        full = os.path.join(old, path)
        after = open(full, "rb").read() if os.path.isfile(full) else None
    dest = os.path.join(target, rename(path))
    if after is None:
        print("deleted ", path, "- remove by hand if it still applies")
        continue
    try:
        new, prev = rename(after.decode()), rename((before or b"").decode())
    except UnicodeDecodeError:
        print("binary  ", path, "- copy by hand")
        continue
    if not os.path.exists(dest):
        if before is not None:
            bad += 1
            print("MOVED   ", path, "- its file is gone here; port by hand")
            continue
        os.makedirs(os.path.dirname(dest), exist_ok=True)
        open(dest, "w").write(new)
        print("new     ", rename(path))
        continue
    tmp = [os.path.join(target, f".port-{n}") for n in ("base", "new")]
    open(tmp[0], "w").write(prev)
    open(tmp[1], "w").write(new)
    r = subprocess.run(["git", "merge-file", "-L", "here", "-L", "base", "-L", "ported", dest, *tmp])
    [os.remove(t) for t in tmp]
    bad += r.returncode != 0
    print("merged  " if r.returncode == 0 else "CONFLICT", rename(path))
print("needs work:", bad)
sys.exit(bool(bad))
