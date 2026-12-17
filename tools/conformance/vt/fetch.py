#!/usr/bin/env python3
"""Fetch the vte parser expectations used by Extensions/Vt/tests/conformance.jai.

The source is alacritty/vte at the commit `tools/test-data.toml` pins.

PYTHONPATH=tools python3 tools/conformance/vt/fetch.py
"""
from pathlib import Path

from toolkit.download import cache_dir
from toolkit.test_data import repo_file, source


def fetch() -> Path:
    """Return the cached source file containing the public parser test cases."""
    repo_file("vte", "src/lib.rs")
    return cache_dir() / "test-data" / "vte" / source("vte").commit / "src" / "lib.rs"


if __name__ == "__main__":
    print(fetch())
