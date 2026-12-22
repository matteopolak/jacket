#!/usr/bin/env python3
"""Fetch the pure-Python WebSocket interop peer into the download cache.

Example: python3 tools/conformance/websocket/fetch.py
The wheel can be put on `sys.path` directly; no installation is needed.
"""
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.test_data import archive


def fetch():
    """Return the SHA-256 verified peer wheel, e.g. for an interop subprocess's `sys.path`."""
    return archive("websockets")


if __name__ == "__main__":
    print(fetch())
