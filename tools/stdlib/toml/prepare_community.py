"""Unpack the pinned community TOML parser (sjorsdonkers/toml-jai) for the comparisons.

    python3 prepare_community.py --archive /tmp/toml-jai.tar.gz --output /tmp/toml-imports

Only the pinned archive is accepted. Existing checkouts are never replaced. The library is
third-party code: compile and run it only through the tools/bench Sandbox.
"""
from __future__ import annotations
import argparse
import io
import json
from pathlib import Path, PurePosixPath
import tarfile
import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from run import fetch

HERE = Path(__file__).resolve().parent


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--archive', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    pin = json.loads((HERE / 'community-pin.json').read_text(encoding='utf-8'))
    args.archive.parent.mkdir(parents=True, exist_ok=True)
    data = fetch(args.archive, pin['archive_url'], pin['archive_sha256'])
    target = args.output.resolve() / 'toml-jai'
    if target.exists():
        raise RuntimeError('checkout already exists; use a fresh output directory')
    files = 0
    with tarfile.open(fileobj=io.BytesIO(data)) as archive:
        for entry in archive.getmembers():
            parts = PurePosixPath(entry.name).parts
            if len(parts) < 2:
                continue
            relative = PurePosixPath(*parts[1:])
            if '..' in relative.parts or relative.is_absolute() or entry.issym() or entry.islnk():
                raise RuntimeError('unsafe archive member')
            if not entry.isfile():
                continue
            output = target.joinpath(*relative.parts)
            output.parent.mkdir(parents=True, exist_ok=True)
            output.write_bytes(archive.extractfile(entry).read())
            files += 1
    print(json.dumps(dict(revision=pin['revision'], archive_sha256=pin['archive_sha256'], opaque_files=files)))


if __name__ == '__main__':
    main()
