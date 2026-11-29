"""Checks every dependency's licence against licenses.txt (run by test.sh).

Reads `cargo metadata`; our own workspace crates are skipped. Exit code 1 lists the
packages whose licence expression can't be satisfied with the allowed licences."""
import json
import re
import subprocess
import sys
from pathlib import Path

here = Path(__file__).resolve().parent
allowed = {l.strip() for l in (here / "licenses.txt").read_text().splitlines() if l.strip() and not l.startswith("#")}


def ok(expr: str) -> bool:
    """SPDX expression with OR / AND / WITH and parentheses; "/" is old-style OR."""
    tokens = re.findall(r"\(|\)|[^\s()]+", expr.replace("/", " OR "))
    pos = 0

    def term():
        nonlocal pos
        if pos < len(tokens) and tokens[pos] == "(":
            pos += 1
            v = any_of()
            pos += 1  # ")"
            return v
        name = tokens[pos] if pos < len(tokens) else ""
        pos += 1
        if pos + 1 < len(tokens) and tokens[pos] == "WITH":
            name = f"{name} WITH {tokens[pos + 1]}"
            pos += 2
        return name in allowed

    def all_of():
        nonlocal pos
        v = term()
        while pos < len(tokens) and tokens[pos] == "AND":
            pos += 1
            v = term() and v
        return v

    def any_of():
        nonlocal pos
        v = all_of()
        while pos < len(tokens) and tokens[pos] == "OR":
            pos += 1
            v = all_of() or v
        return v

    return bool(tokens) and any_of()


meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--locked", "--offline"],
                                 cwd=here, check=True, capture_output=True, text=True).stdout)
ours = set(meta["workspace_members"])
bad = [f"{p['name']} {p['version']}: {p.get('license') or 'no licence given'}"
       for p in meta["packages"] if p["id"] not in ours and not ok(p.get("license") or "")]
if bad:
    print("Dependencies with a licence that is not allowed (licenses.txt):")
    print("\n".join(sorted(bad)))
    sys.exit(1)
print(f"Licences: {len(meta['packages']) - len(ours)} dependencies allowed")
