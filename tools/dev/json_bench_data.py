#!/usr/bin/env python3
"""Fetch the real-world inputs for `jacket bench --path stdlib/Extensions/Json`.

    python3 tools/dev/json_bench_data.py

Writes target/json-bench-data, or $JACKET_OUTPUT_DIR/json-bench-data. An explicit
output directory may be passed as the first argument. Files retain their upstream
provenance: simdjson examples and nativejson-benchmark (MIT).
"""

import os
import sys
from pathlib import Path


sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.test_data import repo_file
from repo_output import output_dir

FILES = [
    ("twitter.json", "simdjson", "jsonexamples/"),
    ("canada.json", "nativejson-benchmark", "data/"),
    ("citm_catalog.json", "simdjson", "jsonexamples/"),
]


def fetch_data(target=None):
    target = target or output_dir("json-bench-data")
    os.makedirs(target, exist_ok=True)

    for name, entry, folder in FILES:
        path = os.path.join(target, name)

        if not os.path.exists(path):
            Path(path).write_bytes(repo_file(entry, folder + name))

        print("%s: %d bytes" % (path, os.path.getsize(path)))


if __name__ == "__main__":
    fetch_data(sys.argv[1] if len(sys.argv) > 1 else None)
