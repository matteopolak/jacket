"""Fetch pinned csv-spectrum fixtures and make the CSV benchmark input.

Run with python3 tools/conformance/csv/fetch.py.
"""
from __future__ import annotations

import tarfile
from pathlib import Path

import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from repo_output import output_dir
from toolkit.test_data import archive, source as pin



def fetch() -> Path:
    """Materialize only CSV and expected JSON files from the verified archive."""
    packed = archive("csv-spectrum")
    target = output_dir("csv-conformance")
    prefix = f"csv-spectrum-{pin('csv-spectrum').commit}/"
    with tarfile.open(packed) as tar:
        for member in tar:
            relative = member.name.removeprefix(prefix)
            path = Path(relative)
            if member.isfile() and len(path.parts) == 2 and path.parts[0] in ("csvs", "json"):
                destination = target / relative
                destination.parent.mkdir(parents=True, exist_ok=True)
                source = tar.extractfile(member)
                assert source is not None
                destination.write_bytes(source.read())
    # Upstream's expected JSON gives a different phone number than its own CSV.
    expected = target / "json" / "location_coordinates.json"
    expected.write_bytes(expected.read_bytes().replace(b'"1234567890"', b'"2095257564"'))
    return target


def bench_input() -> Path:
    """A ~50 MB CSV of quoted and unquoted columns for `jacket bench` and bench.py."""
    benchmark = output_dir("csv-conformance", "bench.csv")
    row = b'12345,"Ada, Lovelace",3.14159,true,"a ""quoted"" line"\r\n'
    if not benchmark.exists():
        benchmark.parent.mkdir(parents=True, exist_ok=True)
        with benchmark.open("wb") as out:
            out.write(b"id,name,value,active,note\r\n")
            block = row * 10000
            for _ in range(50_000_000 // len(block) + 1):
                out.write(block)
    return benchmark


if __name__ == "__main__":
    print(fetch())
    print(bench_input())
