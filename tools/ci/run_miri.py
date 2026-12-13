#!/usr/bin/env python3
"""Run every library test of the crates with unsafe code under Miri, except the ones listed in SKIP.

    python3 tools/ci/run_miri.py [extra cargo-miri test arguments]
    python3 tools/ci/run_miri.py --check

Coverage is opt-out: a new test runs under Miri unless a `SKIP` entry names it, and every entry says
why (Miri cannot call foreign functions, run inline assembly or switch stacks, and some tests are
too slow to interpret). `--check` lists the tests (under Miri, so it shares the run's build) and
fails when an entry has no reason or matches no test, so the list cannot go stale. See docs/tools/unsafe-code.md and
docs/tools/sanitizers.md.
"""

import os
import subprocess
import sys

# The crates whose library tests run under Miri.
CRATES = ["jaic", "jaic-syntax"]

# Per crate, libtest name filters left out (a test whose name contains one is skipped), each with
# the reason Miri cannot run it.
SLOW = "too slow under Miri"
SKIP: dict[str, dict[str, str]] = {
    "jaic": {},
    "jaic-syntax": {
        "citations::tests::every_catalogued_source_has_a_url": SLOW,
        "ast::walk::tests::extent_of_a_unary_chain_is_linear": SLOW,
        "doc_comments::model::tests::": SLOW,
        "filesystem::tests::native_stamp_changes_when_an_edit_keeps_size_and_time": "sets a file's modified time, which Miri does not support",
    },
}

# The interpreter reaches program memory through host addresses (`ProgramMemory`), which is
# integer-to-pointer casting with exposed provenance.
FLAGS = ["-Zmiri-permissive-provenance"]


def listed(crate: str, env: dict[str, str]) -> list[str]:
    """The names of `crate`'s library tests."""
    out = subprocess.run(
        ["cargo", "miri", "test", "-q", "-p", crate, "--lib", "--", "--list", "--format", "terse"],
        check=True,
        capture_output=True,
        text=True,
        env=env,
    ).stdout
    return [line.removesuffix(": test") for line in out.splitlines() if line.endswith(": test")]


def problems(skip: dict[str, dict[str, str]], tests: dict[str, list[str]]) -> list[str]:
    """Each skip entry with no reason, or that matches none of its crate's tests."""
    found = []
    for crate, entries in skip.items():
        if crate not in tests:
            found.append(f"{crate}: not in CRATES")
            continue
        for name, reason in entries.items():
            if not reason.strip():
                found.append(f"{crate}: {name}: no reason")
            if not any(name in test for test in tests[crate]):
                found.append(f"{crate}: {name}: matches no test")
    return found


def main() -> int:
    env = dict(os.environ)
    env["MIRIFLAGS"] = " ".join([env.get("MIRIFLAGS", ""), *FLAGS]).strip()
    if sys.argv[1:] == ["--check"]:
        found = problems(SKIP, {crate: listed(crate, env) for crate in CRATES})
        for line in found:
            print(line, file=sys.stderr)
        return 1 if found else 0

    status = 0
    for crate in CRATES:
        command = ["cargo", "miri", "test", "-p", crate, "--lib", *sys.argv[1:], "--"]
        for name in SKIP.get(crate, {}):
            command += ["--skip", name]
        print("+", " ".join(command), flush=True)
        status = subprocess.call(command, env=env) or status
    return status


if __name__ == "__main__":
    sys.exit(main())
