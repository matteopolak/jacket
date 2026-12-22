#!/usr/bin/env python3
"""Unpack Go's BSD-licensed ZIP/TAR test fixtures from a pinned source archive into
`target/archive-conformance/`, where `stdlib/Extensions/Archive/tests/conformance.jai` reads them.
`tools/portable/build_portable.py data` runs this too.

Example: python3 tools/conformance/archive/fetch.py
"""
import base64
import tarfile

import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from repo_output import output_dir
from toolkit.test_data import archive as test_archive



def fetch():
    """Verify the source digest and unpack only regular fixture files, never Go/Jai sources."""
    packed = test_archive("go")
    target = output_dir("archive-conformance")
    with tarfile.open(packed) as archive:
        for member in archive:
            for kind in ("zip", "tar"):
                prefix = f"src/archive/{kind}/testdata/"
                inside = member.name.split("/", 1)[-1]
                if member.isfile() and inside.startswith(prefix):
                    name = inside[len(prefix):]
                    if "/" in name or name in (".", ".."):
                        raise ValueError(name)
                    output = target / kind / name
                    output.parent.mkdir(parents=True, exist_ok=True)
                    data = archive.extractfile(member).read()
                    if name.endswith(".base64"):
                        output = output.with_suffix("")
                        data = base64.b64decode(data)
                    output.write_bytes(data)
    return target


if __name__ == "__main__":
    print(fetch())
