#!/usr/bin/env python3
"""Fetches PostgreSQL's test suites at pinned versions for the Postgres conformance runs.

The source tarballs are downloaded once into the download cache and checked against their
SHA-256; only the test directories are unpacked, under `target/pg-conformance/src/<version>/`.
Nothing is copied into the repository (docs/postgres/conformance.md).

    python3 tools/conformance/pg/fetch.py            # every pinned version
    python3 tools/conformance/pg/fetch.py 17         # one major version
"""

from __future__ import annotations

import argparse
import re
import shutil
import tarfile
from pathlib import Path


import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from repo_output import shared_output_dir
from toolkit.test_data import archive, entries

# Major version: (release, entry name) of each `postgresql-<major>` entry of tools/test-data.toml.
VERSIONS = {
    name.removeprefix("postgresql-"): (entry.get("version"), name)
    for name, entry in entries().items()
    if name.startswith("postgresql-")
}

def major_of(version: str) -> str:
    """The major version of a `pg_config --version` number: "17" for 17.11, "19" for 19rc1."""
    match = re.match(r"\d+", version)
    if not match:
        raise ValueError(f"not a PostgreSQL version: {version}")
    return match.group(0)


# The parts of the source tree the runners use.
SUITES = (
    "src/test/regress",
    "src/test/authentication",
    "src/test/ssl",
    "src/test/perl",
    "src/interfaces/libpq/t",
    "src/test/modules/libpq_pipeline",
    "src/bin/psql/t",
    "contrib/spi",  # autoinc and refint, which the regression suite's triggers test loads
)


def source_dir(major: str) -> Path:
    """Where the unpacked suites of one major version live."""
    return shared_output_dir("pg-conformance", "src", VERSIONS[major][0])


def fetch(major: str) -> Path:
    release, entry = VERSIONS[major]
    target = source_dir(major)
    stamp = target / ".complete"
    # The stamp names the release and the parts unpacked, so adding a suite unpacks again.
    contents = "\n".join([release, *SUITES]) + "\n"
    if stamp.exists() and stamp.read_text(encoding="utf-8") == contents:
        return target

    packed = archive(entry)
    prefix = f"postgresql-{release}/"

    if target.exists():
        shutil.rmtree(target)
    target.mkdir(parents=True)

    with tarfile.open(packed, "r:bz2") as tar:
        members = []
        for member in tar.getmembers():
            if not member.name.startswith(prefix):
                continue
            relative = member.name[len(prefix):]
            if any(relative == suite or relative.startswith(suite + "/") for suite in SUITES):
                member.name = relative
                members.append(member)
        tar.extractall(target, members=members, filter="data")

    stamp.write_text(contents, newline="\n", encoding="utf-8")
    return target


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("majors", nargs="*", help=f"major versions: {', '.join(VERSIONS)} (default: all)")
    args = parser.parse_args()
    unknown = [major for major in args.majors if major not in VERSIONS]
    if unknown:
        parser.error(f"unknown version {unknown[0]}; pinned: {', '.join(VERSIONS)}")
    for major in args.majors or VERSIONS:
        print(fetch(major))


if __name__ == "__main__":
    main()
