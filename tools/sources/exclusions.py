#!/usr/bin/env python3
"""Repositories that are not sources for citations.

A repository whose owner has opened an issue or pull request on matteopolak/jacket has used jacket, so its code may
reflect this standard library. It is cited nowhere. The same goes for a repository that holds a `jacket.toml`.
`docs/sources/excluded-owners.tsv` lists the owners, one per line: `login<TAB>reason`. A line `owner/repo<TAB>reason`
excludes that one repository; the lines for repositories with a `jacket.toml` are written by `--toml`.

    owners = load_owners(path)
    exclusions = Exclusions(owners, extra={"https://github.com/o/r"})
    "https://github.com/ctzcs/jailib" in exclusions    # True

    problems = citation_problems(cites, exclusions)    # one message per citation of an excluded repository

Refresh the list from the issue tracker (needs `gh`), keeping the reason column and the repository lines, and add the
repositories under `corpus/upstream` that hold a `jacket.toml`:

    python3 tools/sources/exclusions.py --refresh --toml corpus/upstream
"""

from __future__ import annotations

import argparse
import subprocess
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT

OWNERS = ROOT / "docs/sources/excluded-owners.tsv"
TRACKER = "matteopolak/jacket"
REASON = f"opened an issue or pull request on {TRACKER}"
# The tracker's owner and automation accounts are not users of jacket.
NOT_USERS = {"matteopolak", "dependabot[bot]", "github-actions[bot]"}


def load_owners(path: Path = OWNERS) -> dict[str, str]:
    """Lower-cased login to reason."""
    out = {}
    for line in path.read_text(encoding="utf-8").splitlines():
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
        url = normalize(url)
        return url in self.extra or owner_of(url) in self.owners or "/".join(url.split("/")[-2:]) in self.owners


def with_jacket_toml(repos: Path) -> list[str]:
    """URLs of the repositories in `repos` (folders named `owner--repo`) that hold a `jacket.toml`."""
    found = []
    for folder in sorted(repos.iterdir()):
        if "--" in folder.name and any(folder.rglob("jacket.toml")):
            owner, repo = folder.name.split("--", 1)
            found.append(f"https://github.com/{owner}/{repo}")
    return found


def citation_problems(cites, exclusions: Exclusions) -> list[str]:
    """A message for each citation of a repository (`owner/repo` key) that `exclusions` holds."""
    return [
        f"{c.declaration}: `[@{c.key}, {c.locator}]`: a repository owned by someone who used jacket, or one holding a "
        "`jacket.toml`, is not a source (docs/sources/excluded-owners.tsv)"
        for c in sorted(set(cites))
        if "/" in c.key and f"https://github.com/{c.key}" in exclusions
    ]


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
        text=True, encoding="utf-8",
    ).stdout
    return sorted({a for a in out.split() if a.lower() not in NOT_USERS}, key=str.lower)


TOML_REASON = "holds a jacket.toml"


def render(logins, reasons: dict[str, str], repos=()) -> str:
    """The file: the logins, then the repositories (`owner/repo`), each with its reason."""
    rows = {name: reasons.get(name.lower(), REASON) for name in logins}
    rows |= {r: reasons.get(r.lower(), TOML_REASON) for r in repos}
    return "".join(f"{name}\t{reason}\n" for name, reason in sorted(rows.items(), key=lambda kv: ("/" in kv[0], kv[0].lower())))


def main() -> int:
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    ap.add_argument("--refresh", action="store_true")
    ap.add_argument("--toml", type=Path, help="folder of `owner--repo` checkouts to scan for a `jacket.toml`")
    args = ap.parse_args()
    if args.refresh:
        old = load_owners() if OWNERS.exists() else {}
        repos = {k for k in old if "/" in k}
        if args.toml:
            repos |= {u.removeprefix("https://github.com/").lower() for u in with_jacket_toml(args.toml)}
        OWNERS.write_text(render(tracker_authors(), old, sorted(repos)), encoding="utf-8")
    print(f"{len(load_owners())} excluded owners", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
