#!/usr/bin/env python3
"""The staged files that still exist after the commit, one per line, for one language. In a merge, files staged
as the merged branch has them are left out.

    python3 tools/dev/staged_files.py [jai|rust|shell|shell-all|all|all-files]      (default: all)

Shared by the pre-commit hook, `just fmt|lint --staged` and CI's shellcheck job. Rust means the workspace
(crates/**/*.rs), as in CI. Shell means *.sh files and files whose first line is a sh, bash, dash or ksh
shebang; `shell` lists the staged ones, `shell-all` every file in the index. Neither is part of `all`, which is
what the formatters take. `all-files` lists every staged file.
"""

from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

KINDS = ("jai", "rust", "shell", "shell-all", "all", "all-files")
# The shebang of a shell script, as `git grep` reads it; only a match on the first line counts.
SHEBANG = r"^#!.*[/ ](ba|da|k)?sh( |$)"


def git(root: Path, *args: str) -> list[str]:
    done = subprocess.run(["git", "-c", "core.quotepath=off", *args], cwd=root, capture_output=True, text=True,
                          encoding="utf-8")
    # `git grep` exits 1 when nothing matched; an empty list is not an error.
    if done.returncode not in (0, 1):
        raise SystemExit(f"git {args[0]} failed: {done.stderr.strip()}")
    return [line for line in done.stdout.split("\n") if line]


def staged(root: Path) -> list[str]:
    # Added, copied, modified or renamed: deletions have nothing left to check.
    diff = ("diff", "--cached", "--name-only", "--diff-filter=ACMR")
    files = git(root, *diff)
    merging = subprocess.run(["git", "rev-parse", "-q", "--verify", "MERGE_HEAD"], cwd=root, capture_output=True)
    if merging.returncode == 0:
        # A file staged exactly as the merged branch has it was checked on that branch: keep only the files
        # that differ from it (resolved conflicts and this branch's own changes).
        theirs = set(git(root, *diff, "MERGE_HEAD"))
        files = [f for f in files if f in theirs]
    return files


def shell_files(root: Path) -> list[str]:
    """Every file in the index that is a shell script, sorted."""
    named = git(root, "ls-files", "*.sh")
    first = re.compile(r"^(.*):1:#!")
    shebang = [m.group(1) for line in git(root, "grep", "--cached", "-I", "-n", "-E", SHEBANG)
               if (m := first.match(line))]
    return sorted({*named, *shebang})


def listing(kind: str, root: Path) -> list[str]:
    if kind == "shell-all":
        return shell_files(root)
    files = staged(root)
    if kind == "shell":
        scripts = set(shell_files(root))
        return [f for f in files if f in scripts]
    wanted = {"jai": lambda f: f.endswith(".jai"),
              "rust": lambda f: f.startswith("crates/") and f.endswith(".rs"),
              "all-files": lambda f: True}
    wanted["all"] = lambda f: wanted["jai"](f) or wanted["rust"](f)
    return [f for f in files if wanted[kind](f)]


def main(argv: list[str]) -> int:
    kind = argv[0] if argv else "all"
    if len(argv) > 1 or kind not in KINDS:
        print(f"usage: staged_files.py [{'|'.join(KINDS)}]", file=sys.stderr)
        return 2
    top = subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True, encoding="utf-8")
    if top.returncode:
        sys.stderr.write(top.stderr)
        return 1
    for name in listing(kind, Path(top.stdout.strip())):
        print(name)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
