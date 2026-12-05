"""List the declarations in `stdlib/internal` that no public module reaches.

Run from the repository root with a built `jailint` (`JAILINT` names it, default `jailint`):

    PYTHONPATH=tools python3 tools/stdlib/unreachable_internal.py

For each of three targets it writes a program that imports every public module and runs
`jailint --library` over `stdlib/internal` with that program as the context, then prints the
declarations that are unreachable on all three, as `path:line:name`. Modules that refuse a
target (`tests/compiler/stdlib-targets.txt`) are left out of that target's program. A file
only one target loads cannot be unreachable on the others, so it is never listed.
"""

import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from toolkit.repo import ROOT

TARGETS = (("macos", "arm64"), ("linux", "x64"), ("windows", "x64"))
FINDING = re.compile(r"`([^`]+)` is not used by anything.*\n\s*--> (\S+?):(\d+):")


def public_modules() -> list[str]:
    """Every importable module outside `internal`, by import name."""
    stdlib = ROOT / "stdlib"
    modules = []

    for folder in sorted(p for p in stdlib.iterdir() if p.is_dir() and p.name != "internal"):
        if folder.name == "Extensions":
            modules += [
                f"Extensions/{p.name}" for p in sorted(folder.iterdir()) if (p / "module.jai").exists()
            ]
        elif (folder / "module.jai").exists():
            modules.append(folder.name)

    modules += [p.stem for p in sorted(stdlib.glob("*.jai"))]
    return modules


def refused(target: str) -> set[str]:
    """The modules that do not check for `target`, from the list the target test keeps."""
    names = set()

    for line in (ROOT / "tests/compiler/stdlib-targets.txt").read_text().splitlines():
        if line.startswith("skip "):
            names.add(line[5:].strip())
        elif match := re.match(r"(\S+) (\S+): ", line):
            if match.group(2) == target:
                names.add(match.group(1))

    return names


def unreachable(os_name: str, cpu: str, scratch: Path) -> set[tuple[str, int, str]]:
    """What `jailint --library` reports for one target."""
    skip = refused(f"{os_name}-{cpu}")
    imports = [f'M{i} :: #import "{m}";' for i, m in enumerate(m for m in public_modules() if m not in skip)]
    context = scratch / f"all_modules_{os_name}_{cpu}.jai"

    context.write_text("\n".join(imports) + "\nmain :: () {}\n")
    run = subprocess.run(
        [
            os.environ.get("JAILINT", "jailint"),
            "--library",
            "-W",
            "unreachable_declaration",
            "-os",
            os_name,
            "-cpu",
            cpu,
            "--allow-incomplete",
            "--context",
            str(context),
            str(ROOT / "stdlib/internal"),
        ],
        capture_output=True,
        text=True,
        cwd=ROOT,
        env=dict(os.environ, JAIC_STDLIB=str(ROOT / "stdlib")),
    )

    # Findings exit non-zero; only a run that printed no finding and still failed is a failure.
    found = {(m.group(2), int(m.group(3)), m.group(1)) for m in FINDING.finditer(run.stdout + run.stderr)}

    if run.returncode != 0 and not found:
        raise SystemExit(f"jailint failed for {os_name}-{cpu} (exit {run.returncode}):\n{run.stderr or run.stdout}")

    return found


def main() -> int:
    with tempfile.TemporaryDirectory() as scratch:
        found = [unreachable(o, c, Path(scratch)) for o, c in TARGETS]

    for path, line, name in sorted(set.intersection(*found)):
        print(f"{path}:{line}:{name}")

    return 0


if __name__ == "__main__":
    sys.exit(main())
