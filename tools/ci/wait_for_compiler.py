#!/usr/bin/env python3
"""Waits for a build job of the same workflow run and downloads the artifact it uploaded.

A leg that needs the compiler of a sibling job can finish its own setup first and call this, instead of
queueing behind `needs:`:

    python3 tools/ci/wait_for_compiler.py --job "stdlib compiler build (windows-x64)" \\
        --artifact windows-stdlib-compiler-x64 --out target/x86_64-pc-windows-msvc/release

It reads GITHUB_REPOSITORY, GITHUB_RUN_ID and GH_TOKEN (the token needs `actions: read`), and fails with a
message when the job fails or is cancelled, or when `--timeout` seconds pass.
"""

import argparse
import json
import os
import subprocess
import sys
import time


def verdict(jobs, name):
    """`success`, `failed` or `waiting` for the job called `name` among the run's `jobs`."""
    for job in jobs:
        if job["name"] != name:
            continue
        if job["status"] != "completed":
            return "waiting"
        return "success" if job["conclusion"] == "success" else "failed"
    return "waiting"


def gh(*args):
    done = subprocess.run(["gh", *args], capture_output=True, text=True, encoding="utf-8")
    if done.returncode != 0:
        raise ChildProcessError(f"gh {args[0]} failed: {done.stderr.strip()}")
    return done.stdout


def look(repo, run, name):
    """The `verdict` on the job now. GitHub not answering says nothing about the job, so it is still `waiting`:
    the next look, before the same deadline, asks again."""
    try:
        pages = json.loads(gh("api", "--paginate", "--slurp", f"repos/{repo}/actions/runs/{run}/jobs?per_page=100"))
    except ChildProcessError as error:
        print(f"wait_for_compiler: {error}", flush=True)
        return "waiting"
    return verdict([job for page in pages for job in page["jobs"]], name)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--job", required=True)
    parser.add_argument("--artifact", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--timeout", type=int, default=2700)
    parser.add_argument("--interval", type=int, default=15)
    args = parser.parse_args()
    repo, run = os.environ["GITHUB_REPOSITORY"], os.environ["GITHUB_RUN_ID"]
    deadline = time.monotonic() + args.timeout
    polls = args.timeout // args.interval + 1

    for _ in range(polls):
        state = look(repo, run, args.job)

        if state == "success":
            gh("run", "download", run, "--repo", repo, "--name", args.artifact, "--dir", args.out)
            print(f"downloaded {args.artifact} into {args.out}")
            return
        if state == "failed":
            sys.exit(f"wait_for_compiler: the job `{args.job}` did not succeed, so there is no compiler to test")
        if time.monotonic() > deadline:
            break
        time.sleep(args.interval)

    sys.exit(f"wait_for_compiler: `{args.job}` had not finished after {args.timeout} seconds")


if __name__ == "__main__":
    main()
