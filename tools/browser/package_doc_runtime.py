#!/usr/bin/env python3
"""Pack the browser compiler bundle that `jacket doc` copies into a site as `jacket-playground-<version>.tar.gz`.

    package_doc_runtime.py --bundle DIR --version X.Y.Z --output DIR

The archive holds the files `jacket doc` reads (crates/jacket/src/doc/playground.rs): the four it requires and
every file `examples.json` lists. The same bundle always packs to the same bytes, so the release workflow can
give its SHA-256 to the `jacket` builds, which pin it. Prints the SHA-256 on the last line.
"""

import argparse
import gzip
import io
import json
from pathlib import Path
import re
import sys
import tarfile

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.hashing import sha256_file

REQUIRED = ("jai_wasm.wasm", "engine.mjs", "jaifmt-playground.jai", "examples.json")
VERSION = re.compile(r"\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?")


def archive_name(version):
    return f"jacket-playground-{version}.tar.gz"


def listed_files(bundle):
    """The paths of the bundle the archive holds, in a fixed order."""
    names = list(REQUIRED)
    for name in REQUIRED:
        if not (bundle / name).is_file():
            raise SystemExit(f"{bundle} has no {name}; build it with tools/browser/build_scripting_wasm.py --release")
    index = json.loads((bundle / "examples.json").read_text())
    for entry in index["examples"]:
        for file in [*entry["files"], *entry.get("assets", [])]:
            path = f"{entry['name']}/{file}"
            parts = path.split("/")
            if "\\" in path or ":" in path or any(part in ("", ".", "..") for part in parts):
                raise SystemExit(f"examples.json lists an unsafe path {path!r}")
            if not (bundle / path).is_file():
                raise SystemExit(f"{bundle} has no {path}, which examples.json lists")
            names.append(path)
    return sorted(set(names))


def pack(bundle, version, output):
    """Writes the archive into `output` and returns its path."""
    if not VERSION.fullmatch(version):
        raise SystemExit(f"not a version: {version!r}")
    output.mkdir(parents=True, exist_ok=True)
    destination = output / archive_name(version)
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode="w", format=tarfile.PAX_FORMAT) as tar:
        for name in listed_files(bundle):
            data = (bundle / name).read_bytes()
            info = tarfile.TarInfo(name)
            info.size = len(data)
            info.mode = 0o644
            info.mtime = 0
            info.uid = info.gid = 0
            info.uname = info.gname = ""
            tar.addfile(info, io.BytesIO(data))
    # mtime 0 and no file name in the gzip header keep the bytes the same on every run.
    with destination.open("wb") as file, gzip.GzipFile(fileobj=file, mode="wb", mtime=0, filename="", compresslevel=9) as zipped:
        zipped.write(raw.getvalue())
    return destination


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--bundle", type=Path, required=True)
    parser.add_argument("--version", required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    archive = pack(args.bundle, args.version, args.output)
    print(f"{archive} {archive.stat().st_size} bytes")
    print(sha256_file(archive))


if __name__ == "__main__":
    main()
