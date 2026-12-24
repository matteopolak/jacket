#!/usr/bin/env python3
"""Every release archive holds the same Metal declarations: each platform generates its own copy from the pinned
headers, with no macOS SDK, and a file that differs between two archives, or two Apple targets, fails.

    python3 tools/ci/check_metal_same.py dist/jacket-*.tar.gz dist/jacket-*.zip
"""

import argparse
import hashlib
import sys
import tarfile
import zipfile
from collections.abc import Iterator
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from ci import release_smoke

FOLDER = "Extensions/Bindings/Metal"


def members(archive: Path) -> Iterator[tuple[str, bytes]]:
    """The path below the archive's top folder and the bytes of each of Metal's files in it."""
    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive) as opened:
            for name in opened.namelist():
                if f"/{FOLDER}/" in name and not name.endswith("/"):
                    yield name.split("/", 1)[1], opened.read(name)
        return
    with tarfile.open(archive) as opened:
        for member in opened:
            # A hard link to an identical file reads as that file.
            if f"/{FOLDER}/" in member.name and not member.isdir():
                yield member.name.split("/", 1)[1], opened.extractfile(member).read()


def differences(archives: list[Path]) -> list[str]:
    """What an archive lacks, and which files do not have the one content their name has elsewhere."""
    found = []
    contents: dict[str, dict[str, list[str]]] = {name: {} for name in release_smoke.METAL_FILES}
    for archive in archives:
        held = dict(members(archive))
        for target in release_smoke.METAL_TARGETS:
            for name, seen in contents.items():
                path = f"bindings/{target}/{FOLDER}/{name}"
                if not held.get(path):
                    found.append(f"{archive.name} lacks {path}")
                    continue
                seen.setdefault(hashlib.sha256(held[path]).hexdigest(), []).append(f"{archive.name}: {path}")
    for name, seen in contents.items():
        if len(seen) > 1:
            found.append(f"{name} differs: " + "; ".join(f"{digest[:8]} in {where[0]}" for digest, where in seen.items()))
    return found


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("archives", nargs="+", type=Path)
    found = differences(parser.parse_args().archives)
    for line in found:
        print(f"error: {line}")
    return int(bool(found))


if __name__ == "__main__":
    sys.exit(main())
