#!/usr/bin/env python3
"""Move a single-file module of `stdlib/internal` into the one module that imports it.

An internal module that only one module uses needs no module of its own, and its alias at the
import (`ArrayScan :: #import "internal/array-scan";`) is a name that exists only to reach it.
The script writes the internal file into the user module as `<name>.jai`, loaded by that
module's `module.jai`, renames its public names with `--prefix` so they cannot collide with the
user's own, rewrites every `Alias.name` to the prefixed name, and removes the import and the
internal folder. It stops without changing anything when the internal module has more than one
file, when anything outside the user module (including a test) imports it, or when a prefixed
name is already declared in the user module.

    PYTHONPATH=tools python3 tools/dev/move_internal_module.py array-scan Basic --prefix array_scan_

The public names are the declarations before the file's `#scope_file`; the rest stay private to
the new file. Check the result with `jacket test --path stdlib/<Module>` and `jailint`.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

from toolkit.repo import ROOT

STDLIB = ROOT / "stdlib"
DECL = re.compile(r"^([A-Za-z_]\w*)\s*::", re.M)
SCOPE_FILE = re.compile(r"^#scope_file\b.*$", re.M)


def importers(name: str) -> list[Path]:
    """Every file below stdlib that imports `internal/<name>`, with the folder's own files left out."""
    pattern = re.compile(
        r'#import(?:,\w+)?\s*"(?:\.\./)*internal/' + re.escape(name) + r'"'
    )
    own = STDLIB / "internal" / name
    return [
        p
        for p in sorted(STDLIB.rglob("*.jai"))
        if own not in p.parents and pattern.search(p.read_text())
    ]


def move(name: str, module: str, prefix: str, write: bool) -> list[str]:
    """Do the move (or only check it) and return what it changed, one line each."""
    source_dir = STDLIB / "internal" / name
    files = sorted(source_dir.glob("*"))
    if [f.name for f in files] != ["module.jai"]:
        sys.exit(
            f"{source_dir} must hold only module.jai; it holds {[f.name for f in files]}"
        )

    user_dir = STDLIB / module
    users = importers(name)
    outside = [
        p
        for p in users
        if user_dir not in p.parents or "tests" in p.relative_to(user_dir).parts
    ]
    if not users or outside:
        sys.exit(
            f"only {module} may import internal/{name}, outside its tests; found {[str(p.relative_to(ROOT)) for p in outside or users]}"
        )

    text = (source_dir / "module.jai").read_text()
    marker = SCOPE_FILE.search(text)
    public_part = text[: marker.start()] if marker else text
    names = DECL.findall(public_part)
    private = DECL.findall(text[len(public_part) :])
    taken = {n for f in user_dir.glob("*.jai") for n in DECL.findall(f.read_text())}
    clash = [n for n in [prefix + n for n in names] + private if n in taken]
    if clash:
        sys.exit(f"{module} already declares {clash}")

    rename = {n: prefix + n for n in names}
    body = text
    for old, new in rename.items():
        body = re.sub(rf"\b{re.escape(old)}\b", new, body)
    target = user_dir / f"{name}.jai"
    changes = [
        f"write {target.relative_to(ROOT)} with {', '.join(rename.values()) or 'no public names'}"
    ]
    edits: dict[Path, str] = {target: "#scope_module\n\n" + body}

    alias_line = re.compile(
        r'^(\w+)\s*::\s*#import(?:,\w+)?\s*"(?:\.\./)*internal/'
        + re.escape(name)
        + r'";\n',
        re.M,
    )
    for path in users:
        content = path.read_text()
        for alias in alias_line.findall(content):
            content = re.sub(
                rf"\b{alias}\.(\w+)",
                lambda m: rename.get(m.group(1), m.group(0)),
                content,
            )
        content = alias_line.sub("", content)
        edits[path] = content
        changes.append(f"rewrite {path.relative_to(ROOT)}")

    module_file = user_dir / "module.jai"
    content = edits.get(module_file, module_file.read_text())
    loads = list(re.finditer(r'^#load "[^"]+";\n', content, re.M))
    at = loads[-1].end() if loads else len(content)
    edits[module_file] = content[:at] + f'#load "{name}.jai";\n' + content[at:]
    changes.append(f"load {name}.jai from {module_file.relative_to(ROOT)}")

    if write:
        for path, content in edits.items():
            path.write_text(content)
        subprocess.run(
            ["git", "rm", "-q", "-r", "-f", str(source_dir)], cwd=ROOT, check=True
        )
    return changes + [f"remove {source_dir.relative_to(ROOT)}"]


def main() -> None:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument(
        "name", help="the folder below stdlib/internal, such as array-scan"
    )
    parser.add_argument("module", help="the module that is to hold it, such as Basic")
    parser.add_argument(
        "--prefix", default="", help="put before each public name, such as array_scan_"
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="print what would change and change nothing",
    )
    args = parser.parse_args()
    for line in move(args.name, args.module, args.prefix, not args.dry_run):
        print(line)


if __name__ == "__main__":
    main()
