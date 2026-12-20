#!/usr/bin/env python3
"""Compare the sources in `tools/test-data.toml` with their upstream and list the ones behind; `--update` moves them.

A `repo` entry with a `tag` follows the repository's latest stable release (the commit and the tag move together); one
without follows the head of its default branch. A `url` entry follows its `feed` when it has one:

    feed = "pypi:websockets"             a PyPI project; the entry's file of the newest version
    feed = "github-release:owner/repo"   the repository's releases, the version being the tag without `tag_prefix`
    feed = "github-tags:owner/repo"      its tags, matched by `tag_pattern` (groups joined with `.`) and `series`

The entry's `version` is replaced by the newest one in its `url`, and the new `sha256` comes from PyPI, or from the
downloaded file. Only a release or commit at least 14 days old counts, the rule `check_action_pins.py` uses. An entry
with no feed is never listed, nor is one with `follow = false`. Format: docs/maintainers/tools/test-data.md.

Usage (from the repository root):

    python3 tools/ci/check_test_data.py             # print the entries that are behind
    python3 tools/ci/check_test_data.py --update    # rewrite them in tools/test-data.toml to the newest eligible

scheduled_report.py puts the same list on the wiki's Scheduled checks page.

Exit status: 0 done, 3 GitHub or PyPI could not be read. Set `GITHUB_TOKEN` or `GH_TOKEN` to raise GitHub's rate limit.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import urllib.error
import urllib.parse
from dataclasses import dataclass
from datetime import datetime, timezone

from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from check_action_pins import tag_commit, version
from toolkit import github
from toolkit.age_policy import MIN_AGE
from toolkit.download import fetch
from toolkit.github import LookupFailed
from toolkit.hashing import sha256_bytes
from toolkit.test_data import FILE, Source, entries

DEFAULT_TAG = r"v?(\d+(?:\.\d+)*)"
PYPI = "https://pypi.org/pypi/{}/json"


@dataclass(frozen=True)
class Row:
    name: str
    current: str
    latest: str
    commit: str
    tag: str | None
    url: str | None = None
    sha256: str | None = None
    version: str | None = None


def parse_time(text: str) -> datetime:
    return datetime.fromisoformat(text.replace("Z", "+00:00")).astimezone(timezone.utc)


def dotted(text: str) -> tuple[int, ...]:
    return tuple(int(part) for part in text.split("."))


def newest(entry: Source, now: datetime, api=github.get) -> tuple[str, str | None] | None:
    """`(commit, tag)` of the newest eligible upstream state of a `repo` entry; `None` when there is none."""
    tag = entry.get("tag")
    if tag:
        found = None
        for release in api(f"/repos/{entry.repo}/releases?per_page=30"):
            name = release.get("tag_name", "")
            if release.get("draft") or release.get("prerelease") or not version(name) or not release.get("published_at"):
                continue
            if now - parse_time(release["published_at"]) >= MIN_AGE and (found is None or version(name) > version(found)):
                found = name
        commit = tag_commit(api, entry.repo, found) if found else None
        return (commit, found) if commit else None
    cutoff = urllib.parse.quote((now - MIN_AGE).strftime("%Y-%m-%dT%H:%M:%SZ"))
    branch = api(f"/repos/{entry.repo}")["default_branch"]
    commits = api(f"/repos/{entry.repo}/commits?sha={urllib.parse.quote(branch)}&until={cutoff}&per_page=1")
    return (commits[0]["sha"], None) if commits else None


def pypi_json(project: str) -> dict:
    try:
        return json.loads(fetch(PYPI.format(project)))
    except (OSError, ValueError, urllib.error.URLError) as error:
        raise LookupFailed(f"could not read PyPI's {project}: {error}") from error


def feed_versions(entry: Source, now: datetime, api, pypi) -> dict[str, tuple[str | None, str | None]]:
    """The eligible versions of a `url` entry's feed, each with the file's url and sha256 when the feed gives them."""
    kind, _, target = entry.get("feed").partition(":")
    found: dict[str, tuple[str | None, str | None]] = {}
    if kind == "pypi":
        project = pypi(target)
        wanted = entry.url.rsplit("/", 1)[1]
        for release, files in project["releases"].items():
            if not re.fullmatch(r"\d+(?:\.\d+)*", release):
                continue
            name = wanted.replace(entry.get("version"), release)
            for file in files:
                if file["filename"] == name and not file.get("yanked") and now - parse_time(file["upload_time_iso_8601"]) >= MIN_AGE:
                    found[release] = (file["url"], file["digests"]["sha256"])
    elif kind == "github-release":
        prefix = entry.get("tag_prefix", "")
        for release in api(f"/repos/{target}/releases?per_page=30"):
            name = release.get("tag_name", "")
            if release.get("draft") or release.get("prerelease") or not name.startswith(prefix) or not release.get("published_at"):
                continue
            if re.fullmatch(r"\d+(?:\.\d+)*", name[len(prefix) :]) and now - parse_time(release["published_at"]) >= MIN_AGE:
                found[name[len(prefix) :]] = (None, None)
    elif kind == "github-tags":
        pattern = re.compile(entry.get("tag_pattern", DEFAULT_TAG))
        candidates = {}
        for page in (1, 2, 3):
            for tag in api(f"/repos/{target}/tags?per_page=100&page={page}"):
                match = pattern.fullmatch(tag["name"])
                if match:
                    candidates[".".join(match.groups())] = tag["commit"]["sha"]
        series = entry.get("series")
        # Newest first, and only until one is old enough: each age is one request.
        for number in sorted(candidates, key=dotted, reverse=True):
            if series and not (number.startswith(series + ".") or number == series):
                continue
            when = parse_time(api(f"/repos/{target}/commits/{candidates[number]}")["commit"]["committer"]["date"])
            if now - when >= MIN_AGE:
                found[number] = (None, None)
                break
    else:
        raise LookupFailed(f"{entry.name}: unknown feed {entry.get('feed')!r}")
    series = entry.get("series")
    return {v: pair for v, pair in found.items() if not series or v.startswith(series + ".") or v == series}


def url_row(entry: Source, now: datetime, api=github.get, pypi=pypi_json) -> Row | None:
    current = entry.get("version")
    if not current:
        raise LookupFailed(f"{entry.name}: a feed needs `version`")
    versions = feed_versions(entry, now, api, pypi)
    if not versions:
        return None
    best = max(versions, key=dotted)
    if dotted(best) <= dotted(current):
        return None
    url, digest = versions[best]
    return Row(entry.name, current, best, "", None, url or entry.url.replace(current, best), digest, best)


def behind(table: dict[str, Source], now: datetime, api=github.get, pypi=pypi_json) -> list[Row]:
    """The entries whose pin is not the newest eligible upstream state."""
    rows = []
    for entry in table.values():
        if entry.get("follow") is False:
            continue
        if entry.repo:
            found = newest(entry, now, api)
            if found and found[0] != entry.commit:
                commit, tag = found
                rows.append(Row(entry.name, entry.get("tag") or entry.commit, tag or commit, commit, tag))
        elif entry.get("feed"):
            row = url_row(entry, now, api, pypi)
            if row:
                rows.append(row)
    return rows


def with_digest(row: Row) -> Row:
    """The row with the new file's sha256, downloaded when the feed did not give it."""
    if row.url is None or row.sha256:
        return row
    digest = sha256_bytes(fetch(row.url, timeout=600))
    return Row(row.name, row.current, row.latest, row.commit, row.tag, row.url, digest, row.version)


def rewrite(text: str, rows: list[Row]) -> str:
    """`text` with each row's entry moved to its commit (and tag), or to its new url, sha256 and version."""
    for row in rows:
        section = re.compile(rf"(?ms)^\[{re.escape(row.name)}\]\n.*?(?=^\[|\Z)")
        match = section.search(text)
        body = match[0]
        if row.url:
            body = re.sub(r'(?m)^url = ".*"$', lambda _: f'url = "{row.url}"', body)
            body = re.sub(r'(?m)^sha256 = ".*"$', lambda _: f'sha256 = "{row.sha256}"', body)
            body = re.sub(r'(?m)^version = ".*"$', lambda _: f'version = "{row.version}"', body)
        else:
            body = re.sub(r'(?m)^commit = ".*"$', f'commit = "{row.commit}"', body)
            if row.tag:
                body = re.sub(r'(?m)^tag = ".*"$', f'tag = "{row.tag}"', body)
        text = text[: match.start()] + body + text[match.end() :]
    return text


def short(text: str) -> str:
    return text[:9] if re.fullmatch(r"[0-9a-f]{40}", text) else text


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--update", action="store_true", help="move the entries that are behind")
    args = parser.parse_args()
    try:
        rows = behind(entries(), datetime.now(timezone.utc))
        if args.update:
            rows = [with_digest(row) for row in rows]
    except LookupFailed as error:
        print(error, file=sys.stderr)
        return 3
    for row in rows:
        print(f"{row.name}: pinned {short(row.current)}, latest {short(row.latest)}")
    if args.update and rows:
        FILE.write_text(rewrite(FILE.read_text(encoding="utf-8"), rows), encoding="utf-8")
        print(f"updated {len(rows)} entr{'y' if len(rows) == 1 else 'ies'} in {FILE.name}")
    elif not rows:
        print("every test data source is current")
    return 0


if __name__ == "__main__":
    sys.exit(main())
