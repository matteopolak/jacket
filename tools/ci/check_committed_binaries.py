#!/usr/bin/env python3
"""Fail when a tracked or staged file is a compiled program, object or static library that is not a fixture kept on
purpose (KEPT below).

A file is told by its first bytes, not its name: ELF, Mach-O, PE and COFF, wasm, and `ar` archives. The bytes are
read from git's index, so a staged file counts whatever the working copy holds now.
"""

import subprocess
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT

# The binaries the repository holds on purpose, each with why.
KEPT = {
    "crates/jaic/tests/fixtures/windows-imports/gnu-x64.a": "import library that windows_imports.rs reads",
    "crates/jaic/tests/fixtures/windows-imports/ms-arm64.lib": "import library that windows_imports.rs reads",
    "crates/jaic/tests/fixtures/windows-imports/ms-x64.lib": "import library that windows_imports.rs reads",
    "stdlib/Extensions/Embedded/tests/embedded-binary-test/image.elf": "the image the Embedded binary test reads",
}

MACH_O = (b"\xfe\xed\xfa\xce", b"\xce\xfa\xed\xfe", b"\xfe\xed\xfa\xcf", b"\xcf\xfa\xed\xfe",
          b"\xca\xfe\xba\xbe", b"\xca\xfe\xba\xbf")
# A COFF object starts with its machine: x86, x64, ARM and ARM64.
COFF_MACHINES = (b"\x4c\x01", b"\x64\x86", b"\xc4\x01", b"\x64\xaa")


def kind(data: bytes) -> str | None:
    """What kind of compiled file `data` is, or None."""
    if data.startswith(b"\x7fELF"):
        return "ELF"
    if data.startswith(MACH_O):
        return "Mach-O"
    if data.startswith(b"\0asm"):
        return "wasm"
    if data.startswith(b"!<arch>\n"):
        return "static library"
    if data.startswith(b"MZ"):
        # The DOS header says where the PE signature is.
        at = int.from_bytes(data[0x3C:0x40], "little")
        return "PE" if len(data) >= 0x40 and data[at:at + 4] == b"PE\0\0" else None
    # A COFF object has no magic number: a known machine, some sections and no optional header. One with many
    # sections starts with 0, 0xFFFF and a version.
    plain = data[:2] in COFF_MACHINES and len(data) >= 20 and data[2:4] != b"\0\0" and data[16:18] == b"\0\0"
    big = data.startswith(b"\0\0\xff\xff") and data[6:8] in COFF_MACHINES
    return "PE" if plain or big else None


def staged_files(root: Path):
    """Each file of git's index and its contents."""
    listed = subprocess.run(["git", "-C", root, "ls-files", "-s", "-z"], check=True, capture_output=True).stdout
    entries = []
    for line in filter(None, listed.split(b"\0")):
        described, name = line.split(b"\t", 1)
        mode, blob = described.split()[:2]
        # Neither a link (120000) nor a submodule (160000) holds a file's bytes.
        if mode.startswith(b"100"):
            entries.append((name.decode("utf-8", "surrogateescape"), blob))
    with subprocess.Popen(["git", "-C", root, "cat-file", "--batch"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE) as git:
        for name, blob in entries:
            git.stdin.write(blob + b"\n")
            git.stdin.flush()
            size = int(git.stdout.readline().split()[2])
            yield name, git.stdout.read(size + 1)[:size]
        git.stdin.close()


def errors(root: Path = ROOT, kept: dict[str, str] = KEPT) -> list[str]:
    found, held = [], set()
    for name, data in staged_files(root):
        what = kind(data)
        if what is None:
            continue
        if name in kept:
            held.add(name)
        else:
            found.append(f'{name}: {what} file. Unstage it with `git restore --staged -- "{name}"`, or, once '
                         f'committed, `git rm --cached -- "{name}"`; a fixture kept on purpose is listed in KEPT in '
                         "tools/ci/check_committed_binaries.py")
    found += [f"{name}: listed in KEPT, but no tracked binary file" for name in sorted(set(kept) - held)]
    return found


def main():
    found = errors()
    if found:
        sys.exit("\n".join(found))
    print("Committed binaries check passed")


if __name__ == "__main__":
    main()
