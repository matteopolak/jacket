#!/usr/bin/env python3
"""Fail when a packaged Linux executable or library needs a newer glibc than the release floor.

Each Linux archive is built on an Ubuntu LTS runner, so what it links asks only for glibc
versions that system has: Ubuntu 24.04 for x86-64 (TPDE needs its C++ library), Ubuntu 22.04 for
arm64. A symbol the C library gained later (Rust's
standard library binds `pidfd_spawnp` weakly, glibc 2.39) still names its version, and an
older loader then warns on every start. Usage: check_glibc_floor.py <package folder>.
"""

import platform
import re
import subprocess
import sys
from pathlib import Path

# The glibc of each architecture's release runner: ubuntu-24.04 and ubuntu-22.04-arm.
FLOORS = {"x86_64": (2, 39), "aarch64": (2, 35)}
FLOOR = FLOORS.get(platform.machine(), (2, 35))

NEED = re.compile(r"Name: GLIBC_(\d+(?:\.\d+)*)\b")


def versions(readelf_output):
    """The glibc versions a `readelf -V -W` listing says the file needs."""
    return {
        tuple(int(part) for part in match.group(1).split("."))
        for match in NEED.finditer(readelf_output.split(".gnu.version_r", 1)[-1])
    }


def too_new(readelf_output, floor=FLOOR):
    return sorted(v for v in versions(readelf_output) if v > floor)


def is_elf(path):
    with open(path, "rb") as file:
        return file.read(4) == b"\x7fELF"


def main(folder):
    problems = []
    checked = 0
    for path in sorted(Path(folder).rglob("*")):
        if not path.is_file() or path.is_symlink() or not is_elf(path):
            continue
        listing = subprocess.run(
            ["readelf", "-V", "-W", str(path)],
            check=True,
            capture_output=True,
            text=True, encoding="utf-8",
        ).stdout
        checked += 1
        for version in too_new(listing):
            name = "GLIBC_" + ".".join(map(str, version))
            problems.append(f"{path}: needs {name}, newer than the floor")
    for problem in problems:
        print(problem, file=sys.stderr)
    floor = ".".join(map(str, FLOOR))
    print(f"{checked} ELF files checked against glibc {floor}")
    return 1 if problems or checked == 0 else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
