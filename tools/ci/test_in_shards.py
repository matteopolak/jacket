#!/usr/bin/env python3
"""Run one package's tests with its largest test binary split over several processes.

    python3 tools/ci/test_in_shards.py --package jai-language-server --test integration --size 200 \
        -- <cargo test flags> -- <test binary flags>

`--slice 2/3` runs one of three equal parts of the large binary's processes, for a run that is
split over several jobs; the first slice also runs everything else of the package.

Everything of the package runs, as a plain `cargo test -p <package>` would: its library and
binaries, the test targets other than the large one, and its doc tests. The large binary runs as
several `cargo test` invocations, each with at most `--size` tests named with `--exact`. A binary
that holds more than a thousand tests in one process grows without bound under ThreadSanitizer
(about 25 MB a test, so the runner ends the job before the last test), and a process that is
cut short at a test limit shows only the tests that ran. Every shard runs even when an earlier one
fails; the exit code is the first failure's. Used by `.github/workflows/sanitizers.yml`.
"""

import argparse
import json
import subprocess
import sys


def shards(names, size):
    """`names` in groups of at most `size`, in order."""
    return [names[start : start + size] for start in range(0, len(names), size)]


def sliced(groups, part):
    """The groups that slice `part` ("2/3": the second of three) runs: every third one, from the second."""
    index, count = (int(number) for number in part.split("/"))

    if not 1 <= index <= count:
        raise ValueError(f"no slice {part}")

    return groups[index - 1 :: count]


def listed(output):
    """The test names in the `--list --format terse` output of a test binary."""
    return sorted(line[: -len(": test")] for line in output.splitlines() if line.endswith(": test"))


def other_test_targets(metadata, package, large):
    """The names of the package's test targets except `large`."""
    found = []

    for entry in metadata["packages"]:
        if entry["name"] == package:
            for target in entry["targets"]:
                if "test" in target["kind"] and target["name"] != large:
                    found.append(target["name"])

    return sorted(found)


def has_library(metadata, package):
    return any(
        entry["name"] == package and any(kind in ("lib", "rlib") for target in entry["targets"] for kind in target["kind"])
        for entry in metadata["packages"]
    )


def cargo_test(cargo_flags, selection, test_flags):
    command = ["cargo", "test", *cargo_flags, *selection]

    if test_flags is not None:
        command += ["--", *test_flags]

    print("+", " ".join(command), flush=True)
    return subprocess.run(command, check=False).returncode


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--package", required=True)
    parser.add_argument("--test", required=True, help="the test target to split")
    parser.add_argument("--size", type=int, required=True, help="most tests in one process")
    parser.add_argument("--slice", default="1/1", help="which part of the large binary's processes to run")
    parser.add_argument("flags", nargs=argparse.REMAINDER, help="-- cargo flags [-- test binary flags]")
    args = parser.parse_args(argv)
    flags = args.flags[1:] if args.flags[:1] == ["--"] else args.flags
    cargo_flags, test_flags = (flags[: flags.index("--")], flags[flags.index("--") + 1 :]) if "--" in flags else (flags, [])
    metadata = json.loads(subprocess.run(["cargo", "metadata", "--no-deps", "--format-version", "1"], check=True, capture_output=True, text=True, encoding="utf-8").stdout)
    first_failure = 0

    def record(code):
        nonlocal first_failure
        first_failure = first_failure or code

    others = ["--lib", "--bins"] if has_library(metadata, args.package) else ["--bins"]

    for name in other_test_targets(metadata, args.package, args.test):
        others += ["--test", name]

    first_slice = args.slice.split("/")[0] == "1"

    if first_slice:
        record(cargo_test(cargo_flags, ["-p", args.package, *others], test_flags))

    if first_slice and has_library(metadata, args.package):
        record(cargo_test(cargo_flags, ["-p", args.package, "--doc"], test_flags))

    selection = ["-p", args.package, "--test", args.test]
    listing = subprocess.run(
        ["cargo", "test", *cargo_flags, *selection, "--", "--list", "--format", "terse"],
        check=False,
        capture_output=True,
        text=True,
        encoding="utf-8",
    )

    if listing.returncode != 0:
        sys.stderr.write(listing.stderr)
        return listing.returncode

    names = listed(listing.stdout)

    if not names:
        print(f"{args.test} lists no tests", file=sys.stderr)
        return 1

    groups = sliced(shards(names, args.size), args.slice)

    for number, group in enumerate(groups, 1):
        print(f"::group::{args.test}: process {number} of {len(groups)} ({len(group)} tests)", flush=True)
        record(cargo_test(cargo_flags, selection, [*test_flags, "--exact", *group]))
        print("::endgroup::", flush=True)

    return first_failure


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
