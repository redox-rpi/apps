#!/usr/bin/env python3
"""Add packages from a freshly published flat repo into an existing flat repo
without touching what is already there.

  merge-into-repo.py <from> <into> [--dry-run]

A package missing in <into> is copied (.pkgar and .toml) and added to
<into>/repo.toml. A package already in <into> is left alone; if its blake3
differs it is reported. Both repos must have the same key.
"""
import shutil
import sys
import tomllib
from pathlib import Path

src, dst = Path(sys.argv[1]), Path(sys.argv[2])
dry = "--dry-run" in sys.argv

if (src / "id_ed25519.pub.toml").read_bytes() != (dst / "id_ed25519.pub.toml").read_bytes():
    sys.exit("different repository keys")

new = tomllib.loads((src / "repo.toml").read_text())["packages"]
text = (dst / "repo.toml").read_text()
old = tomllib.loads(text)["packages"]

added = []
for name, blake in sorted(new.items()):
    if name in old:
        state = "same" if old[name] == blake else "DIFFERENT, kept"
        print(f"keep  {name} ({state})")
        continue
    print(f"add   {name} {blake}")
    added.append((name, blake))
    if not dry:
        for ext in (".pkgar", ".toml"):
            shutil.copy2(src / f"{name}{ext}", dst / f"{name}{ext}")

if added and not dry:
    head, _, body = text.partition("[packages]\n")
    lines = [l for l in body.splitlines() if l.strip()]
    lines += [f'{n} = "{b}"' for n, b in added]
    lines.sort()
    tmp = dst / "repo.toml.new"
    tmp.write_text(head + "[packages]\n" + "\n".join(lines) + "\n")
    tomllib.loads(tmp.read_text())
    tmp.replace(dst / "repo.toml")
print(f"{len(added)} added")
