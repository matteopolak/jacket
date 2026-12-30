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
import os
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit import github


def verdict(job):
    """`success`, `failed` or `waiting` for a job as GitHub gives it; None is a job it does not list yet."""
    if job is None or job["status"] != "completed":
        return "waiting"
    return "success" if job["conclusion"] == "success" else "failed"


def gh(*args):
    done = subprocess.run(["gh", *args], capture_output=True, text=True, encoding="utf-8")
    if done.returncode != 0:
        raise ChildProcessError(f"gh {args[0]} failed: {done.stderr.strip()}")
    return done.stdout


def look(repo, run, name, job):
    """The job called `name` as it is now, or None when the run does not list it yet. `job` is what the last look saw:
    once it is found, GitHub is asked for that job alone. GitHub not answering says nothing about the job, so what is
    known stays: the next look, before the same deadline, asks again."""
    try:
        if job is not None:
            return github.get(f"/repos/{repo}/actions/jobs/{job['id']}")
        return next((listed for listed in github.run_jobs(repo, run) if listed["name"] == name), None)
    except github.LookupFailed as error:
        print(f"wait_for_compiler: {error}", flush=True)
        return job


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
    job = None

    for _ in range(polls):
        job = look(repo, run, args.job, job)
        state = verdict(job)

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
