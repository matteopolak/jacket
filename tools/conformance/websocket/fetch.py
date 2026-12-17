#!/usr/bin/env python3
"""Fetch the pure-Python WebSocket interop peer into the download cache.

Example: PYTHONPATH=tools python3 tools/conformance/websocket/fetch.py
The wheel can be used directly on PYTHONPATH; no installation is needed.
"""
from toolkit.test_data import archive


def fetch():
    """Return the SHA-256 verified peer wheel, e.g. for an interop subprocess's PYTHONPATH."""
    return archive("websockets")


if __name__ == "__main__":
    print(fetch())
