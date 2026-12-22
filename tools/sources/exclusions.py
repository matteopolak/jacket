#!/usr/bin/env python3
"""Repositories that are not sources for citations.

A repository whose owner has opened an issue or pull request on matteopolak/jacket has used jacket, so its code may
reflect this standard library. It is cited nowhere. The same goes for a repository that holds a `jacket.toml` or
names `jaic`, Jacket's compiler, as a whole word in any text file. `docs/sources/allowed-repos.tsv` lists the
repositories that use that word for something else; a scan does not add them.
`docs/sources/excluded-owners.tsv` lists the owners, one per line: `login<TAB>reason`. A line `owner/repo<TAB>reason`
excludes that one repository; `--scan` writes those lines.

    owners = load_owners(path)
    exclusions = Exclusions(owners, extra={"https://github.com/o/r"})
    "https://github.com/ctzcs/jailib" in exclusions    # True

    problems = citation_problems(cites, exclusions)    # one message per citation of an excluded repository

Refresh the list from the issue tracker (needs `gh`), keeping the reason column and the repository lines, and add the
repositories under `corpus/upstream` that use jacket (`--scan` can be given more than once):

    python3 tools/sources/exclusions.py --refresh --scan corpus/upstream
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT

OWNERS = ROOT / "docs/sources/excluded-owners.tsv"
ALLOWED = ROOT / "docs/sources/allowed-repos.tsv"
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


def load_allowed(path: Path = ALLOWED) -> set[str]:
    """Lower-cased `owner/repo` of the repositories whose use of the word `jaic` does not count."""
    return set(load_owners(path))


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


TOML_REASON = "holds a jacket.toml"
JAIC_REASON = "names jaic"
JAIC = re.compile(rb"\bjaic\b")


def jacket_use(folder: Path) -> str | None:
    """Why the checkout in `folder` counts as using jacket, or None."""
    def files():
        for path in folder.rglob("*"):
            readable = path.is_file() and not path.is_symlink()
            yield path.name, path.read_bytes if readable else None

    return files_use(files())


def files_use(files) -> str | None:
    """`jacket_use` of a file list: `(path, read)` pairs, where `read()` gives the bytes (None: not a file).

    >>> files_use([("src/a.jai", lambda: b"// built with jaic\\n")])
    'names jaic'
    >>> files_use([("a.jai", lambda: b"x"), ("sub/jacket.toml", None)])
    'holds a jacket.toml'
    """
    names_jaic = False
    for path, read in files:
        if path.rsplit("/", 1)[-1] == "jacket.toml":
            return TOML_REASON
        if not names_jaic and read is not None:
            data = read()
            names_jaic = b"\0" not in data and JAIC.search(data) is not None
    return JAIC_REASON if names_jaic else None


def allowed_entry(name: str, reason: str, allowed: set[str]) -> bool:
    """Whether the allow list covers this repository's reason."""
    return reason == JAIC_REASON and name.lower() in allowed


def using_jacket(repos: Path, allowed: set[str] | None = None) -> dict[str, str]:
    """`owner/repo` to reason for each repository in `repos` (folders named `owner--repo`) that uses jacket.

    Repositories in `allowed` (default: `docs/sources/allowed-repos.tsv`) are not listed for naming `jaic`.
    """
    allowed = load_allowed() if allowed is None else allowed
    found = {}
    for folder in sorted(repos.iterdir()):
        if "--" in folder.name and folder.is_dir() and (reason := jacket_use(folder)):
            name = "/".join(folder.name.split("--", 1)).lower()
            if not allowed_entry(name, reason, allowed):
                found[name] = reason
    return found


def citation_problems(cites, exclusions: Exclusions) -> list[str]:
    """A message for each citation of a repository (`owner/repo` key) that `exclusions` holds."""
    return [
        f"{c.declaration}: `[@{c.key}, {c.locator}]`: a repository whose owner used jacket, or that uses it itself, "
        "is not a source (docs/sources/excluded-owners.tsv)"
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


def render(logins, reasons: dict[str, str], repos: dict[str, str]) -> str:
    """The file: the logins, then the repositories (`owner/repo`), each with its reason."""
    rows = {name: reasons.get(name.lower(), REASON) for name in logins} | repos
    return "".join(f"{name}\t{reason}\n" for name, reason in sorted(rows.items(), key=lambda kv: ("/" in kv[0], kv[0].lower())))


def main() -> int:
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    ap.add_argument("--refresh", action="store_true")
    ap.add_argument("--scan", type=Path, action="append", default=[], help="folder of `owner--repo` checkouts to scan for uses of jacket")
    args = ap.parse_args()
    if args.refresh:
        old = load_owners() if OWNERS.exists() else {}
        allowed = load_allowed()
        repos = {k: reason for k, reason in old.items() if "/" in k and not allowed_entry(k, reason, allowed)}
        for folder in args.scan:
            repos |= using_jacket(folder, allowed)
        OWNERS.write_text(render(tracker_authors(), old, repos), encoding="utf-8")
    print(f"{len(load_owners())} excluded owners", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
