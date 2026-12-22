#!/usr/bin/env python3
"""Unpack the pinned DejaVu Sans, the font of the tests that run with `--needs test_font`, and print its path.

The font and its license go to `target/test-font/`. Point `JAIC_TEST_FONT_PATH` at the printed path:

    JAIC_TEST_FONT_PATH="$(python3 tools/conformance/font/fetch.py)" jacket test --needs test_font
"""
from __future__ import annotations

import tarfile
from pathlib import Path

import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from repo_output import output_dir
from toolkit.test_data import archive, source

# The archive's files that are kept, by their name in it below the top folder.
FILES = {"ttf/DejaVuSans.ttf": "DejaVuSans.ttf", "LICENSE": "LICENSE"}


def fetch() -> Path:
    """The unpacked font file, unpacked again only when the pin changes."""
    target = output_dir("test-font")
    stamp = target / ".complete"
    pin = source("dejavu-fonts").sha256
    if not (stamp.exists() and stamp.read_text(encoding="utf-8") == pin):
        target.mkdir(parents=True, exist_ok=True)
        with tarfile.open(archive("dejavu-fonts")) as tar:
            for member in tar.getmembers():
                name = member.name.split("/", 1)[-1]
                if member.isfile() and name in FILES:
                    (target / FILES[name]).write_bytes(tar.extractfile(member).read())
        missing = [name for name in FILES.values() if not (target / name).is_file()]
        if missing:
            raise SystemExit(f"dejavu-fonts: the archive has no {', '.join(missing)}")
        stamp.write_text(pin, newline="\n", encoding="utf-8")
    return target / "DejaVuSans.ttf"


if __name__ == "__main__":
    print(fetch())
