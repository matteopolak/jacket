"""Makes identical files below a folder hard links of one file, so that a tar archive stores it once.

A release holds the declarations of a library of the system (Metal) once for each system that has it, all
the same. tools/ci/package_release.sh runs this on the archive's bindings/:

    python3 tools/ci/link_identical.py jacket-macos-arm64/bindings

A zip file has no hard links and holds every copy.
"""
from __future__ import annotations

import argparse
import hashlib
import os
from pathlib import Path


def link(root: Path) -> int:
    """Replaces every file below `root` that repeats an earlier one with a hard link to it, and returns how many.

    >>> import tempfile
    >>> with tempfile.TemporaryDirectory() as folder:
    ...     _ = (Path(folder) / "a").write_text("same")
    ...     _ = (Path(folder) / "b").write_text("same")
    ...     link(Path(folder))
    1
    """
    first: dict[tuple[str, int], Path] = {}
    linked = 0
    for path in sorted(root.rglob("*")):
        if path.is_symlink() or not path.is_file():
            continue
        # The mode belongs to the file, not the name, so only files with the same one are shared.
        key = (hashlib.sha256(path.read_bytes()).hexdigest(), path.stat().st_mode)
        original = first.setdefault(key, path)
        if original is path or os.path.samefile(original, path):
            continue
        path.unlink()
        os.link(original, path)
        linked += 1
    return linked


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("folder", type=Path)
    folder = parser.parse_args().folder
    if not folder.is_dir():
        raise SystemExit(f"{folder} is not a folder")
    print(f"linked {link(folder)} files below {folder} to an identical one")


if __name__ == "__main__":
    main()
