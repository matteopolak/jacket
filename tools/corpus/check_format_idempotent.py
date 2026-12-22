#!/usr/bin/env python3
"""Check that jaifmt is idempotent on every Jai file of the upstream corpus.

Copies the `.jai` files of the corpus (never compiling or running them) into a scratch folder, formats
the copy, formats it again and lists the files the second run changed. Files jaifmt refuses to format
(input that doesn't lex, unbalanced brackets) stay as they were and cannot differ. Exits 1 when any
file changes on the second run.

    python3 tools/corpus/check_format_idempotent.py --jaifmt target/jaifmt
"""

import argparse
import hashlib
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from repo_output import upstream_root
from toolkit.repo import jaifmt_path


def copy_sources(source: Path, destination: Path) -> int:
    """Copy the regular `.jai` files under `source` to `destination`, keeping their relative paths. Returns how many."""
    count = 0
    for folder, names, files in os.walk(source):
        names[:] = [name for name in names if not (Path(folder) / name).is_symlink()]
        for name in files:
            path = Path(folder) / name
            if not name.endswith(".jai") or path.is_symlink():
                continue
            target = destination / path.relative_to(source)
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, target)
            count += 1
    return count


def digests(root: Path) -> dict[Path, str]:
    """The SHA-256 of every file under `root`, by path relative to it."""
    return {path.relative_to(root): hashlib.sha256(path.read_bytes()).hexdigest() for path in root.rglob("*.jai") if path.is_file()}


def run_jaifmt(jaifmt: Path, root: Path) -> None:
    """Format every file under `root` with the default settings. Files jaifmt refuses make it exit 2, which is expected."""
    result = subprocess.run([str(jaifmt), "--no-config", str(root)], capture_output=True, text=True, check=False)
    if result.returncode not in (0, 2):
        sys.exit(f"{jaifmt} exited {result.returncode}: {result.stderr.strip()[-500:]}")


def unstable_files(jaifmt: Path, source: Path) -> tuple[int, list[Path]]:
    """(files checked, files whose second formatting differs from the first) for the `.jai` files under `source`."""
    with tempfile.TemporaryDirectory(prefix="jaifmt-idempotent-") as scratch:
        root = Path(scratch)
        count = copy_sources(source, root)
        run_jaifmt(jaifmt, root)
        first = digests(root)
        run_jaifmt(jaifmt, root)
        second = digests(root)
    return count, sorted(path for path, digest in second.items() if first[path] != digest)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--jaifmt", type=Path, default=jaifmt_path(), help="the formatter (default: %(default)s)")
    parser.add_argument("--upstream", type=Path, default=upstream_root(), help="the corpus folder (default: %(default)s)")
    args = parser.parse_args()
    if not args.jaifmt.is_file():
        sys.exit(f"{args.jaifmt} not found; build it with `jaic jaifmt/main.jai -O2 -exe {args.jaifmt}`")
    if not args.upstream.is_dir():
        sys.exit(f"{args.upstream} not found; fetch it with `python3 tools/fetch_upstreams.py`")
    count, unstable = unstable_files(args.jaifmt, args.upstream)
    if count == 0:
        sys.exit(f"no .jai file under {args.upstream}; fetch it with `python3 tools/fetch_upstreams.py`")
    print(f"{count} files, {len(unstable)} change on the second run")
    for path in unstable:
        print(f"  {path}")
    return 1 if unstable else 0


if __name__ == "__main__":
    sys.exit(main())
