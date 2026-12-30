#!/usr/bin/env python3
"""List public Jai repositories the upstream corpus does not know yet.

Searches GitHub for repositories that GitHub labels Jai (0 to 4 stars and 5 or more, pushed since the
cutoff), repositories with `.jai` files under any label (code search by file size), and the links of
Jai-Community/awesome-jai. It drops every repository that `tools/fetch_upstreams.py` lists, excludes or
pins as a dependency, every one that used jacket (`tools/sources/exclusions.py`: an excluded owner or
repository, a `jacket.toml`, the word `jaic`), then keeps those where Jai is the substance of the repository: a fifth of the
files, or 20 or more `.jai` files, and fewer than 1500 files in all. It prints each candidate with its
stars, push date and `.jai` count and never pins anything. When GitHub rate-limits the code search for
more than 20 minutes in all, it stops there and marks the result partial (`--json`: `"partial": true`).
Docs: docs/maintainers/tools/upstream-corpus.md.

Usage: python3 tools/corpus/discover_upstreams.py [--days 30 | --since YYYY-MM-DD] [--json]
       python3 tools/corpus/discover_upstreams.py --render FOUND.json     # the table for a saved `--json` result
Needs the GitHub CLI (`gh`), signed in.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import tarfile
import tempfile
import time
from collections import Counter
from urllib.parse import quote
from datetime import datetime, timedelta, timezone

from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
import fetch_upstreams as fetch
from sources import exclusions
from toolkit import download

DEFAULT_DAYS = 30
SEARCH_LIMIT = 1000
# `gh search code` returns at most 1000 hits per query, so `.jai` files are searched in size buckets.
# Code search allows 10 requests a minute, so its pages are fetched one at a time, this far apart.
CODE_SEARCH_INTERVAL = 6.5
# The longest the code search waits in all for rate limits that GitHub states, in seconds.
RATE_LIMIT_BUDGET = 1200
CODE_SIZE_BUCKETS = ("<300", "300..800", "800..2000", "2000..5000", "5000..12000", "12000..40000", ">40000")
# Pages of 100 hits asked for in each bucket. With the largest repositories left out of the query, 6 find more
# repositories than the 10 GitHub allows did with them.
BUCKET_PAGES = 6
# GitHub refuses a query much longer than this many characters.
MAX_QUERY = 800
AWESOME_LIST = "Jai-Community/awesome-jai"
MIN_JAI_FILES = 20
MAX_FILES = 1500
GITHUB_LINK = re.compile(r"https?://github\.com/([A-Za-z0-9_.-]+)/([A-Za-z0-9_.-]+?)(?:\.git)?(?=[/#)\s\"'>\]]|$)")


class GhError(RuntimeError):
    pass


def gh(*args: str) -> str:
    """The standard output of `gh <args>`."""
    try:
        result = subprocess.run(["gh", *args], capture_output=True, text=True, encoding="utf-8")
    except FileNotFoundError:
        raise SystemExit("gh not found: install the GitHub CLI (https://cli.github.com) and sign in")
    if result.returncode != 0:
        raise GhError(f"gh {' '.join(args[:3])} failed: {result.stderr.strip()}")
    return result.stdout


def gh_json(*args: str):
    return json.loads(gh(*args) or "null")


def known_repositories() -> set[str]:
    """Lower-case `owner/repo` of everything the corpus lists, pins as a dependency or excludes."""
    names: set[str] = set()
    for group in (
        fetch.REPOSITORIES,
        fetch.DEPENDENCIES,
        fetch.LIBRARIES,
        fetch.STAR_REPOSITORIES,
        fetch.RECENT_REPOSITORIES,
        fetch.INVENTORY_REPOSITORIES,
        fetch.EXCLUDED_REPOSITORIES,
        fetch.SUBMODULE_SOURCES,
    ):
        names.update(group)
    for _link, target in fetch.MODULE_LINKS:
        names.add(target.split("/")[0].replace("--", "/", 1))
    return {name.lower() for name in names}


def search_labelled(cutoff: str) -> dict[str, dict]:
    """Repositories GitHub labels Jai and pushed since `cutoff`, with 0 to 4 stars and with 5 or more."""
    found: dict[str, dict] = {}
    for stars in ("0..4", ">=5"):
        rows = gh_json(
            "search", "repos", "--language=Jai", f"--stars={stars}", f"--updated=>={cutoff}",
            "--limit", str(SEARCH_LIMIT), "--json", "fullName,stargazersCount,pushedAt,isFork",
        )
        for row in rows or []:
            found[row["fullName"]] = {"stars": row["stargazersCount"], "pushed": row["pushedAt"], "fork": row["isFork"]}
    return found


def rate_limit_wait(error: str) -> float | None:
    """The seconds GitHub asks a client to wait in `error` (`try again in 717s`, `retry-after: 30`), 60 when a rate
    limit names no time, and None when `error` is not a rate limit."""
    text = error.lower()
    if not any(mark in text for mark in ("http 429", "rate limit", "abuse detection", "retry-after")):
        return None
    found = re.search(r"(?:try again|retry(?:-after)?)[: ]+(?:in |after )?(\d+(?:\.\d+)?)", text)
    return float(found.group(1)) if found else 60.0


def bucket_query(bucket: str, hits: Counter[str]) -> str:
    """The search for `.jai` files of the sizes in `bucket`, leaving out the repositories with the most `hits` so far, as
    many as a query holds: they are found already, and a few of them would fill most pages."""
    query = f"extension:jai size:{bucket}"
    for name, _count in hits.most_common():
        longer = f"{query} -repo:{name}"
        if len(longer) > MAX_QUERY:
            break
        query = longer
    return query


def search_code(pause=None, budget: float = RATE_LIMIT_BUDGET) -> tuple[set[str], bool]:
    """Repositories with `.jai` files under any label, and whether the search finished. Pages are fetched one at a time,
    `CODE_SEARCH_INTERVAL` seconds apart. When GitHub answers with a rate limit the search waits as long as it states,
    for `budget` seconds in all; a wait that would pass the budget ends the search with what it has found so far.
    Each bucket leaves out the repositories that filled the pages before it (`bucket_query`), and ends after
    `BUCKET_PAGES` pages or at its first page that lists no new repository."""
    # The compiler's own repository holds more `.jai` files than any other, and is never a candidate.
    hits = Counter({exclusions.TRACKER: 1})
    pause = pause or time.sleep
    waited = 0.0
    for bucket in CODE_SIZE_BUCKETS:
        query = quote(bucket_query(bucket, hits))
        for page in range(1, BUCKET_PAGES + 1):
            rows = None
            # Each retry spends at least one second of the budget, so this ends.
            for _attempt in range(int(budget) + 1):
                try:
                    rows = gh_json("api", f"search/code?q={query}&per_page=100&page={page}")
                    break
                except GhError as error:
                    wait = rate_limit_wait(str(error))
                    if wait is None:
                        raise
                    if waited + wait > budget:
                        print(f"discover_upstreams: code search stopped at {bucket} page {page}: GitHub asks to wait "
                              f"{wait:.0f}s and the budget is {budget:.0f}s; the result is partial", file=sys.stderr)
                        return set(hits) - {exclusions.TRACKER}, False
                    waited += max(wait, 1.0)
                    pause(wait)
            pause(CODE_SEARCH_INTERVAL)
            items = (rows or {}).get("items", [])
            before = len(hits)
            hits.update(item["repository"]["full_name"] for item in items)
            if len(items) < 100 or len(hits) == before:
                break
    return set(hits) - {exclusions.TRACKER}, True


def awesome_links() -> set[str]:
    """`owner/repo` of every GitHub link in the awesome-jai README."""
    text = gh("api", f"repos/{AWESOME_LIST}/readme", "-H", "Accept: application/vnd.github.raw")
    return {f"{owner}/{repo}" for owner, repo in GITHUB_LINK.findall(text)} - {AWESOME_LIST}


def repository_info(name: str) -> dict | None:
    """Stars, push date and fork flag of `name`, or None when it is gone."""
    try:
        data = gh_json("api", f"repos/{name}")
    except GhError:
        return None
    return {"stars": data["stargazers_count"], "pushed": data["pushed_at"], "fork": data["fork"], "branch": data["default_branch"]}


def names_jaic(name: str, branch: str) -> bool:
    """Whether a file of the repository names `jaic`: the fetcher's rule, on the archive of the branch. Reading the files
    asks nothing of the code search, whose rate limit the search for `.jai` files needs."""
    with tempfile.TemporaryDirectory() as scratch:
        packed = Path(scratch) / "source.tar.gz"
        download.fetch_to(f"https://codeload.github.com/{name}/tar.gz/refs/heads/{quote(branch)}", packed)
        with tarfile.open(packed) as tar:
            files = ((entry.name, lambda entry=entry: tar.extractfile(entry).read()) for entry in tar if entry.isreg())
            return exclusions.files_use(files) == exclusions.JAIC_REASON


def tree_counts(name: str, branch: str) -> tuple[int, int] | None:
    """(`.jai` files, all files) in the repository's default branch, or None when GitHub truncates the tree or
    the tree holds a `jacket.toml`."""
    try:
        tree = gh_json("api", f"repos/{name}/git/trees/{branch}?recursive=1")
    except GhError:
        return None
    if tree.get("truncated"):
        return None
    files = [entry["path"] for entry in tree["tree"] if entry["type"] == "blob"]
    if exclusions.files_use((path, None) for path in files):
        return None
    return sum(path.endswith(".jai") for path in files), len(files)


def has_substance(jai: int, total: int) -> bool:
    """Jai is the substance of a repository: a fifth of its files or 20 or more, and fewer than 1500 files in all."""
    return total < MAX_FILES and jai > 0 and (jai * 5 >= total or jai >= MIN_JAI_FILES)


def discover(since: datetime) -> tuple[list[dict], bool]:
    """The new candidates, newest push first, and whether the result is partial (GitHub's rate limit ended the code
    search early)."""
    cutoff = since.strftime("%Y-%m-%d")
    known = known_repositories()
    excluded = exclusions.Exclusions(exclusions.load_owners())
    allowed = exclusions.load_allowed()
    names: dict[str, dict | None] = dict(search_labelled(cutoff))
    code, complete = search_code()
    for name in sorted(code | awesome_links()):
        names.setdefault(name, None)
    candidates = []
    for name in sorted(names):
        if name.lower() in known or f"https://github.com/{name}" in excluded:
            continue
        info = repository_info(name)
        if info is None or info["fork"]:
            continue
        pushed = datetime.fromisoformat(info["pushed"].replace("Z", "+00:00"))
        if pushed < since:
            continue
        counts = tree_counts(name, info["branch"])
        if counts is None or not has_substance(*counts):
            continue
        if not exclusions.allowed_entry(name, exclusions.JAIC_REASON, allowed) and names_jaic(name, info["branch"]):
            continue
        candidates.append({"repository": name, "stars": info["stars"], "pushed": info["pushed"][:10], "jai_files": counts[0], "files": counts[1]})
    return sorted(candidates, key=lambda row: (row["pushed"], row["repository"]), reverse=True), not complete


def render(candidates: list[dict]) -> str:
    if not candidates:
        return "No new Jai repositories.\n"
    lines = [f"{'repository':50} {'stars':>5} {'pushed':10} {'.jai':>5} {'files':>6}"]
    lines += [
        f"{row['repository']:50} {row['stars']:>5} {row['pushed']:10} {row['jai_files']:>5} {row['files']:>6}"
        for row in candidates
    ]
    return "\n".join(lines) + "\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    window = parser.add_mutually_exclusive_group()
    window.add_argument("--days", type=int, default=DEFAULT_DAYS, help=f"pushed within this many days (default {DEFAULT_DAYS})")
    window.add_argument("--since", help="pushed on or after this date (UTC, YYYY-MM-DD)")
    parser.add_argument("--json", action="store_true", help="print the candidates as JSON")
    parser.add_argument("--render", type=Path, metavar="FOUND.json", help="print the table for a saved `--json` result, without searching")
    args = parser.parse_args(argv)
    if args.render:
        sys.stdout.write(render(json.loads(args.render.read_text(encoding="utf-8"))["repositories"]))
        return 0
    if args.since:
        since = datetime.fromisoformat(args.since).replace(tzinfo=timezone.utc)
    else:
        since = datetime.now(timezone.utc) - timedelta(days=args.days)
    candidates, partial = discover(since)
    if args.json:
        sys.stdout.write(json.dumps({"partial": partial, "repositories": candidates}, indent=2) + "\n")
    else:
        sys.stdout.write(render(candidates) + ("The code search stopped early (GitHub rate limit): the list is partial.\n" if partial else ""))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
