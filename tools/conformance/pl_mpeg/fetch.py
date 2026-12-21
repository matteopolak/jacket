#!/usr/bin/env python3
"""Fetch the MPEG-1 clip the `pl_mpeg` decode test reads.

It goes to `target/pl_mpeg-conformance/full_pel.m1v`, where `stdlib/pl_mpeg/tests/decode.jai` reads it.
`tools/portable/build_portable.py data` runs this too. The clip is `mpeg1/full_pel.m1v` of the FFmpeg FATE sample suite
(23 KB, 7 frames of 176x144 video whose motion vectors use full-pixel precision), pinned by digest in
`tools/test-data.toml`.

Example: python3 tools/conformance/pl_mpeg/fetch.py
"""
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from repo_output import output_dir
from toolkit.test_data import archive


def fetch() -> Path:
    target = output_dir("pl_mpeg-conformance")
    target.mkdir(parents=True, exist_ok=True)
    (target / "full_pel.m1v").write_bytes(archive("pl-mpeg-sample").read_bytes())
    return target


if __name__ == "__main__":
    print(fetch())
