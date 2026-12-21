#!/usr/bin/env python3
"""Merges the JUnit files of `jacket test` runs into the table `--partition time:K/N` balances by.

CI's stdlib `jacket test` steps write one JUnit file per mode when JACKET_TEST_TIMES_DIR is set
(tools/ci/stdlib_jacket_test.sh) and upload them as `jacket-test-times-*` artifacts. The table is
not committed: the `record-test-times` job of ci.yml builds it from the legs that finished in a run on main (cancelled
or failed runs too) and saves it in the Actions cache, and the `changes` job restores the newest one into every run's
`tools/ci/test-times.json` (git-ignored). To build one by hand:

    gh run download RUN --pattern 'jacket-test-times-*' --dir "$TMPDIR/times"
    python3 tools/ci/test_times.py "$TMPDIR/times" > tools/ci/test-times.json

A test's entry is its seconds summed over every file it appears in (the modes run), so a test that is slow in
any mode weighs more. Skipped tests are left out. `--only` and `--skip` pick the files of one platform (the
artifact folders are named `jacket-test-times-<platform>-N`), so each OS family gets its own table, and
`--base` keeps the entries of an earlier table for tests the files do not cover, so a run that lost some legs
still gives a whole table.
"""

import argparse
import fnmatch
import json
import sys
import xml.etree.ElementTree as ET
from pathlib import Path


def totals(paths):
    """{test name: seconds} summed over the JUnit files at `paths`."""
    times = {}
    for path in paths:
        try:
            cases = list(ET.parse(path).iter("testcase"))
        except ET.ParseError as error:  # a leg stopped in the middle of writing it
            print(f"test_times: skipping {path}: {error}", file=sys.stderr)
            continue
        for case in cases:
            if case.find("skipped") is not None:
                continue
            name = case.get("name")
            times[name] = times.get(name, 0.0) + float(case.get("time", 0))
    return {name: round(times[name], 3) for name in sorted(times)}


def collect(args, only=None, skip=None):
    """The JUnit files under the files and folders `args`. `only` and `skip` are glob patterns for the names
    of the folders on a file's path (an artifact's name), to tell one platform's files from another's."""
    paths = []
    for arg in args:
        path = Path(arg)
        paths += sorted(path.rglob("*.xml")) if path.is_dir() else [path]
    keep = []
    for path in paths:
        names = path.parts[:-1]
        if only and not any(fnmatch.fnmatch(name, only) for name in names):
            continue
        if skip and any(fnmatch.fnmatch(name, skip) for name in names):
            continue
        keep.append(path)
    return keep


def merge(base, new):
    """The table `base` with each test `new` measured replaced, so a run that measured only some tests
    (a leg that was cancelled, a platform that did not run) keeps what earlier runs recorded for the rest."""
    merged = dict(base)
    merged.update(new)
    return {name: merged[name] for name in sorted(merged)}


def main(argv):
    parser = argparse.ArgumentParser(description="Merge JUnit files into a `--partition-times` table.")
    parser.add_argument("paths", nargs="+", help="JUnit files or folders of them")
    parser.add_argument("--base", help="a table whose entries stay for the tests the files do not measure")
    parser.add_argument("--only", help="glob: only files under a folder with a matching name")
    parser.add_argument("--skip", help="glob: leave out files under a folder with a matching name")
    args = parser.parse_args(argv[1:])
    base = json.loads(Path(args.base).read_text(encoding="utf-8")) if args.base and Path(args.base).is_file() else {}
    json.dump(merge(base, totals(collect(args.paths, args.only, args.skip))), sys.stdout, indent=0)
    print()


if __name__ == "__main__":
    main(sys.argv)
