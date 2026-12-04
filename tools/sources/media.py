"""Keys and catalogue pages for videos and posts, the way `catalogue.py` keys code.

    PYTHONPATH=tools python3 tools/sources/media.py --claims "$JACKET_SOURCES/claims" --sources "$JACKET_SOURCES"

Reads the extracted claims (tools/sources/claims.py) and `inventory/inventory-media.jsonl` for video authors.
Writes, in `--out` (default `docs/sources`):

  media-keys.json  source id to key, append-only like `keys.json`: an id keeps its number for good, a new id
                   gets the next number of its kind, nothing is renumbered or removed.
  videos.md        one `## <category>-N` entry per video: title, URL, date, author.
  posts.md         one `## <kind>-N` entry per post, thread, comment, gist or text: title, URL, date, author.

Source ids are `youtube:<video id>` for videos and the extractor's own id for the rest (`hn:10352876`,
`comment:gclktwv`, `x:1180143117489410050`, `gist:<id>/README.md`, `hmn:hmn-01`).

Only sources that have claims are listed. Running it again with the same inputs changes nothing, except that
dates and titles fill in as they become known.
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

from sources import claims as claim_files
from toolkit.repo import ROOT

# claim `cite.source` of a written source to the key prefix of its posts
POST_KINDS = {
    "reddit-r-jai": "reddit",
    "hacker-news": "hn",
    "x-jblow": "x",
    "handmade-network": "handmade",
    "gists": "gist",
}
VIDEO_ID = re.compile(r"[?&]v=([\w-]{11})")
TIME_PARAM = re.compile(r"[?&]t=\d+s?$")


def source_id(claim: dict) -> str:
    cite = claim["cite"]
    return f"youtube:{cite['source_id']}" if claim["category"] != claim_files.WRITTEN else cite["source_id"]


def key_prefix(claim: dict) -> str:
    """`jblow-streams` for a video in that category, `reddit` for an r/Jai post."""
    if claim["category"] != claim_files.WRITTEN:
        return claim["category"]
    return POST_KINDS.get(claim["cite"]["source"], claim["cite"]["source"])


TIMESTAMP = re.compile(r"\d+:[0-5]\d:[0-5]\d")
CODE_LOCATION = re.compile(r"\S+:\d+")


def locator_problem(key: str, locator: str) -> str | None:
    """Why `locator` is not valid for `key`, or None. Code takes `path:line`, a video `h:mm:ss`, a post nothing
    or a line number."""
    prefix = key.rpartition("-")[0]
    if prefix == "code":
        return None if CODE_LOCATION.fullmatch(locator) else "a code source needs `path:line`"
    if prefix in POST_KINDS.values():
        return None if locator == "" or locator.isdigit() else "a post takes no location or a line number"
    return None if TIMESTAMP.fullmatch(locator) else "a video needs `h:mm:ss`"


def key_order(key: str) -> tuple[str, int]:
    prefix, _, number = key.rpartition("-")
    return prefix, int(number)


def assign_keys(existing: dict[str, str], new: dict[str, str]) -> dict[str, str]:
    """`existing` plus a key for each id of `new` (id to prefix) not in it, in sorted order within each prefix;
    the numbers already given never change."""
    keys = dict(existing)
    top: dict[str, int] = {}
    for key in keys.values():
        prefix, number = key_order(key)
        top[prefix] = max(top.get(prefix, 0), number)
    for sid in sorted(set(new) - set(keys)):
        prefix = new[sid]
        top[prefix] = top.get(prefix, 0) + 1
        keys[sid] = f"{prefix}-{top[prefix]}"
    return keys


def page_url(claim: dict) -> str:
    """The URL of the source without the timestamp of the claim."""
    return TIME_PARAM.sub("", claim["cite"]["url"])


def entries(claims: list[dict], authors: dict[str, str]) -> dict[str, dict]:
    """One entry per source id: `{prefix, title, url, date, author}`. The newest known date, the shortest URL
    and the first non-empty author and title win, so an entry does not depend on claim order."""
    found: dict[str, dict] = {}
    for claim in claims:
        cite = claim["cite"]
        sid = source_id(claim)
        entry = found.setdefault(sid, {"prefix": key_prefix(claim), "title": "", "url": "", "date": "", "author": ""})
        entry["title"] = entry["title"] or cite.get("title") or ""
        entry["url"] = min(filter(None, [entry["url"], page_url(claim)]), key=len)
        entry["date"] = max(entry["date"], cite.get("date") or "")
        entry["author"] = entry["author"] or cite.get("author") or authors.get(cite["source_id"], "")
    return found


def video_authors(sources: Path) -> dict[str, str]:
    """The channel of each video id, from the media inventory."""
    path = sources / "inventory/inventory-media.jsonl"
    authors = {}
    if path.exists():
        for line in path.read_text().splitlines():
            row = json.loads(line)
            found = VIDEO_ID.search(row["url"])
            if found and row.get("author"):
                authors[found.group(1)] = row["author"]
    return authors


def one_line(text: str) -> str:
    return " ".join(text.split())


def render(title: str, intro: str, found: dict[str, dict], keys: dict[str, str], kinds: set[str]) -> str:
    out = [f"# {title}", "", intro, ""]
    chosen = sorted(((keys[s], e) for s, e in found.items() if e["prefix"] in kinds), key=lambda ke: key_order(ke[0]))
    for key, entry in chosen:
        out += [f"## {key}", "", one_line(entry["title"]) or "Untitled", "", entry["url"], ""]
        out.append(f"Date: {entry['date'] or 'unknown'}")
        if entry["author"]:
            out.append(f"Author: {one_line(entry['author'])}")
        out.append("")
    return "\n".join(out).rstrip("\n") + "\n"


def write_pages(found: dict[str, dict], keys: dict[str, str], out: Path) -> None:
    posts = set(POST_KINDS.values())
    videos = {e["prefix"] for e in found.values()} - posts
    (out / "videos.md").write_text(render(
        "Video sources",
        "Public videos, cited as `[@key, h:mm:ss]`: the time is inside the video at the URL below.",
        found, keys, videos))
    (out / "posts.md").write_text(render(
        "Post sources",
        "Public posts, threads, gists and written text, cited as `[@key]` or `[@key, line]`: the line number counts "
        "from the first line of the text at the URL below.",
        found, keys, posts))


def catalogue(claims: list[dict], sources: Path, out: Path) -> dict[str, str]:
    """Write `media-keys.json`, `videos.md` and `posts.md` for the sources of `claims`; return the key of each
    source id. Existing keys are read from `out` and kept."""
    found = entries(claims, video_authors(sources))
    keys_path = out / "media-keys.json"
    existing = json.loads(keys_path.read_text()) if keys_path.exists() else {}
    keys = assign_keys(existing, {sid: e["prefix"] for sid, e in found.items()})
    ordered = dict(sorted(keys.items(), key=lambda kv: key_order(kv[1])))
    keys_path.write_text(json.dumps(ordered, indent=1, ensure_ascii=False) + "\n")
    write_pages(found, ordered, out)
    return ordered


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--claims", type=Path, required=True)
    ap.add_argument("--sources", type=Path, required=True)
    ap.add_argument("--out", type=Path, default=ROOT / "docs/sources")
    args = ap.parse_args()
    claims = claim_files.load_claims(args.claims, claim_files.load_dates(args.sources))
    keys = catalogue(claims, args.sources, args.out)
    print(f"{len(keys)} keys", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
