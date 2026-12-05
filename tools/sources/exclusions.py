#!/usr/bin/env python3
"""Repositories that are not sources for citations.

A repository whose owner has opened an issue or pull request on matteopolak/jacket has used jacket, so its code may
reflect this standard library. It is cited nowhere. The same goes for a repository that holds a `jacket.toml`.
`docs/sources/excluded-owners.tsv` lists the owners, one per line: `login<TAB>reason`.

    owners = load_owners(path)
    exclusions = Exclusions(owners, extra={"https://github.com/o/r"})
    "https://github.com/ctzcs/jailib" in exclusions    # True

Refresh the list from the issue tracker (needs `gh`), keeping the reason column:

    PYTHONPATH=tools python3 tools/sources/exclusions.py --refresh
"""

from __future__ import annotations

import argparse
import subprocess
import sys
from pathlib import Path

from toolkit.repo import ROOT

OWNERS = ROOT / "docs/sources/excluded-owners.tsv"
TRACKER = "matteopolak/jacket"
REASON = f"opened an issue or pull request on {TRACKER}"
# The tracker's owner and automation accounts are not users of jacket.
NOT_USERS = {"matteopolak", "dependabot[bot]", "github-actions[bot]"}


def load_owners(path: Path = OWNERS) -> dict[str, str]:
    """Lower-cased login to reason."""
    out = {}
    for line in path.read_text().splitlines():
        if line.strip() and not line.startswith("#"):
            login, _, reason = line.partition("\t")
            out[login.strip().lower()] = reason.strip()
    return out


def normalize(url: str) -> str:
    url = url.strip().rstrip("/").lower()
    return url[:-4] if url.endswith(".git") else url


def owner_of(url: str) -> str:
    """The lower-cased owner of a repository URL (`https://github.com/owner/repo`) or `owner/repo`."""
    parts = normalize(url).split("/")
    return parts[-2] if len(parts) >= 2 else ""


class Exclusions:
    """A container of repository URLs: `url in exclusions` is true for an excluded repository."""

    def __init__(self, owners: dict[str, str], extra=()):
        self.owners = owners
        self.extra = {normalize(u) for u in extra}

    def __contains__(self, url: str) -> bool:
        return normalize(url) in self.extra or owner_of(url) in self.owners


def with_jacket_toml(repos: Path) -> list[str]:
    """URLs of the repositories in `repos` (folders named `owner--repo`) that hold a `jacket.toml`."""
    found = []
    for folder in sorted(repos.iterdir()):
        if "--" in folder.name and any(folder.rglob("jacket.toml")):
            owner, repo = folder.name.split("--", 1)
            found.append(f"https://github.com/{owner}/{repo}")
    return found


def tracker_authors() -> list[str]:
    out = subprocess.run(
        [
            "gh",
            "api",
            "--paginate",
            f"repos/{TRACKER}/issues?state=all&per_page=100",
            "--jq",
            ".[].user.login",
        ],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    return sorted({a for a in out.split() if a.lower() not in NOT_USERS}, key=str.lower)


def render(logins, reasons: dict[str, str]) -> str:
    return "".join(
        f"{name}\t{reasons.get(name.lower(), REASON)}\n"
        for name in sorted(logins, key=str.lower)
    )


def main() -> int:
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    ap.add_argument("--refresh", action="store_true")
    args = ap.parse_args()
    if args.refresh:
        old = load_owners() if OWNERS.exists() else {}
        OWNERS.write_text(render(tracker_authors(), old))
    print(f"{len(load_owners())} excluded owners", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
