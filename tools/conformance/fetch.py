#!/usr/bin/env python3
"""The one entry point for fetching the published test data (tools/toolkit/test_data.py).

    python3 tools/conformance/fetch.py list        # the suites
    python3 tools/conformance/fetch.py json csv    # some of them
    python3 tools/conformance/fetch.py all         # every suite the stdlib tests read

Each suite's pin is in `tools/test-data.toml`; the module named below turns the download into the files the tests
read under `target/`. `tools/portable/build_portable.py data` fetches `all`. Suites with their own options (`gltf`
samples, `pg`) are not part of `all`; run their `fetch.py` directly.
"""
from __future__ import annotations

import argparse
import importlib
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))

# suite: (module, function). The functions take no arguments and write under target/.
SUITES = {
    "unicode": ("conformance.unicode.fetch", "write_suites"),
    "archive": ("conformance.archive.fetch", "fetch"),
    "gltf": ("conformance.gltf.fetch", "fetch"),
    "csv": ("conformance.csv.fetch", "fetch"),
    "time": ("conformance.time.fetch", "fetch"),
    "utf8": ("conformance.utf8.fetch", "fetch"),
    "float": ("conformance.float.fetch", "fetch"),
    "deflate": ("conformance.deflate.fetch", "fetch"),
    "digest": ("conformance.digest.fetch", "fetch"),
    "uuid": ("conformance.uuid.fetch", "fetch"),
    "time_text": ("conformance.time.text_suite", "fetch"),
    "json": ("conformance.json.fetch", "fetch"),
    "pl_mpeg": ("conformance.pl_mpeg.fetch", "fetch"),
    "llhttp": ("conformance.http.fetch", "main"),
    # The source tree `generate_jpeg.py` builds its reference programs from.
    "libjpeg-turbo": ("conformance.image.generate_jpeg", "fetch"),
}


def fetch(suite: str):
    """Fetch one suite, e.g. `fetch("json")`; returns what the suite's function returns."""
    module, function = SUITES[suite]
    return getattr(importlib.import_module(module), function)()


def fetch_all() -> None:
    for suite in SUITES:
        fetch(suite)


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("suites", nargs="+", help="suite names, `list` or `all`")
    names = parser.parse_args(argv).suites
    if names == ["list"]:
        print("\n".join(SUITES))
    elif names == ["all"]:
        fetch_all()
    else:
        unknown = [n for n in names if n not in SUITES]
        if unknown:
            parser.error(f"unknown suite {', '.join(unknown)}; `list` shows them")
        for name in names:
            print(fetch(name))
    return 0


if __name__ == "__main__":
    sys.exit(main())
