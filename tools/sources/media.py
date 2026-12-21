"""Keys and catalogue pages for videos and posts, the way `catalogue.py` keys code.

    python3 tools/sources/media.py --claims "$JACKET_SOURCES/claims" --sources "$JACKET_SOURCES"

Reads the extracted claims (tools/sources/claims.py) and `inventory/inventory-media.jsonl` for video authors.
Writes, in `--out` (default `docs/sources`):

  media-keys.json  source id to key (tools/sources/keys.py), append-only like `keys.json`: an id keeps its key
                   for good, nothing is renamed or removed.
  videos.md        one `## <channel>-<date>-<title>` entry per video: title, URL, date, author.
  posts.md         one `## <site>-<date>-<title>-<id>` entry per post, thread, comment, gist or text: title, URL,
                   date, author.

Source ids are `youtube:<video id>` for videos and the extractor's own id for the rest (`hn:10352876`,
`comment:gclktwv`, `x:1180143117489410050`, `gist:<id>/README.md`, `hmn:hmn-01`).

Only sources that have claims are listed. With `--cited-in DIR` the sources listed are the ones already in
`media-keys.json` plus those cited as `[@key` in the pages under `DIR`. Running it again with the same inputs changes nothing, except that
dates and titles fill in as they become known (a key never changes when they do).
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from sources import claims as claim_files
from sources import keys as source_keys
from toolkit.repo import ROOT

POST_KINDS = source_keys.POST_SITES
VIDEO_ID = re.compile(r"[?&]v=([\w-]{11})")
TIME_PARAM = re.compile(r"[?&]t=\d+s?$")
REDDIT_THREAD = re.compile(r"/comments/\w+/([^/]+)/")


def source_id(claim: dict) -> str:
    """`youtube:<id>` for a video, the extractor's id for a post, `<URL>@<commit>` for code."""
    cite = claim["cite"]
    if claim["category"] == claim_files.CODE:
        return cite["source_id"]
    return f"youtube:{cite['source_id']}" if claim["category"] != claim_files.WRITTEN else cite["source_id"]


def key_prefix(claim: dict) -> str:
    """`jblow-streams` for a video in that category, `reddit` for an r/Jai post: what kind of source it is, and
    the folder or site it came from."""
    if claim["category"] != claim_files.WRITTEN:
        return claim["category"]
    return POST_KINDS.get(claim["cite"]["source"], claim["cite"]["source"])


TIMESTAMP = re.compile(r"\d+:[0-5]\d:[0-5]\d")
CODE_LOCATION = re.compile(r"\S+:\d+")
SPEC_LOCATION = re.compile(r"[^\s,\]]+")


def locator_problem(key: str, locator: str) -> str | None:
    """Why `locator` is not valid for `key`, or None. Code takes `path:line`, a video `h:mm:ss`, a post nothing
    or a line number, a spec the name it defines."""
    kind = source_keys.kind_of(key)
    if kind == "spec":
        return None if SPEC_LOCATION.fullmatch(locator) else "a spec needs the name it defines"
    if kind == "code":
        return None if CODE_LOCATION.fullmatch(locator) else "a code source needs `path:line`"
    if kind == "post":
        return None if locator == "" or locator.isdigit() else "a post takes no location or a line number"
    return None if TIMESTAMP.fullmatch(locator) else "a video needs `h:mm:ss`"


def wanted_key(sid: str, entry: dict) -> str:
    """The key `entry` (see `entries`) would like: the form of `keys.py` for its kind."""
    if not entry["post"]:
        return source_keys.video_key(source_keys.channel_slug(entry["author"], entry["prefix"]), entry["date"], entry["title"])
    ident = sid.split(":", 1)[-1]
    site, title = entry["prefix"], entry["title"]
    if site == "reddit":
        found = REDDIT_THREAD.search(entry["url"])
        title = found.group(1).replace("_", " ") if found else ""
    elif site == "x":
        title = ""
    elif site == "handmade":
        title = title.split(" | ")[0]
    elif site == "gist":
        gist, _, name = ident.partition("/")
        return source_keys.post_key(site, entry["date"], name, gist[:10])
    return source_keys.post_key(site, entry["date"], title, ident)


def assign_keys(existing: dict[str, str], found: dict[str, dict]) -> dict[str, str]:
    """`existing` plus a key for each source of `found` (see `entries`) not in it; the keys already given never change."""
    return source_keys.assign(existing, {sid: wanted_key(sid, entry) for sid, entry in found.items()})


def page_url(claim: dict) -> str:
    """The URL of the source without the timestamp of the claim."""
    return TIME_PARAM.sub("", claim["cite"]["url"])


def entries(claims: list[dict], authors: dict[str, str]) -> dict[str, dict]:
    """One entry per source id: `{prefix, post, title, url, date, author}` (`prefix` is the folder of a video's claims or
    the site of a post). The newest known date, the shortest URL
    and the first non-empty author and title win, so an entry does not depend on claim order."""
    found: dict[str, dict] = {}
    for claim in claims:
        if claim["category"] == claim_files.CODE:
            continue
        cite = claim["cite"]
        sid = source_id(claim)
        entry = found.setdefault(sid, {"prefix": key_prefix(claim), "post": claim["category"] == claim_files.WRITTEN,
                                       "title": "", "url": "", "date": "", "author": ""})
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
        for line in path.read_text(encoding="utf-8").splitlines():
            row = json.loads(line)
            found = VIDEO_ID.search(row["url"])
            if found and row.get("author"):
                authors[found.group(1)] = row["author"]
    return authors


def one_line(text: str) -> str:
    return " ".join(text.split())


def render(title: str, intro: str, found: dict[str, dict], keys: dict[str, str], kinds) -> str:
    out = [f"# {title}", "", intro, ""]
    chosen = sorted(((keys[s], e) for s, e in found.items() if s in keys and kinds(e)), key=lambda ke: ke[0])
    for key, entry in chosen:
        out += [f"## {key}", "", one_line(entry["title"]) or "Untitled", "", entry["url"], ""]
        out.append(f"Date: {entry['date'] or 'unknown'}")
        if entry["author"]:
            out.append(f"Author: {one_line(entry['author'])}")
        out.append("")
    return "\n".join(out).rstrip("\n") + "\n"


def write_pages(found: dict[str, dict], keys: dict[str, str], out: Path) -> None:
    (out / "videos.md").write_text(render(
        "Video sources",
        "Public videos, cited as `[@key, h:mm:ss]`: the time is inside the video at the URL below.",
        found, keys, lambda e: not e["post"]), encoding="utf-8")
    (out / "posts.md").write_text(render(
        "Post sources",
        "Public posts, threads, gists and written text, cited as `[@key]` or `[@key, line]`: the line number counts "
        "from the first line of the text at the URL below.",
        found, keys, lambda e: e["post"]), encoding="utf-8")


def plan_catalogue(claims: list[dict], sources: Path, existing: dict[str, str], only: set[str] | None = None) -> tuple[dict[str, dict], dict[str, str]]:
    """The entries to list (see `entries`) and the key of every source: `existing` plus the new ones. With `only`
    (source ids), a source that has no key yet is added only if it is in `only`; the ones listed already stay."""
    found = entries(claims, video_authors(sources))
    if only is not None:
        found = {sid: e for sid, e in found.items() if sid in existing or sid in only}
    keys = assign_keys(existing, found)
    return found, dict(sorted(keys.items(), key=lambda kv: kv[1]))


def catalogue(claims: list[dict], sources: Path, out: Path, only: set[str] | None = None,
              pinned: dict[str, str] | None = None) -> dict[str, str]:
    """Write `media-keys.json`, `videos.md` and `posts.md` for the sources of `claims`; return the key of each
    source id. Existing keys are read from `out` and kept, with those of `pinned` added to them; `only` limits the
    sources added (see `plan_catalogue`)."""
    keys_path = out / "media-keys.json"
    existing = {**(json.loads(keys_path.read_text(encoding="utf-8")) if keys_path.exists() else {}), **(pinned or {})}
    found, ordered = plan_catalogue(claims, sources, existing, only)
    keys_path.write_text(json.dumps(ordered, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    write_pages(found, ordered, out)
    return ordered


CITED = re.compile(r"^\[\d+\]: @(\S+)", re.M)


def cited_keys(pages: Path) -> set[str]:
    """The keys of the reference lines `[n]: @key place` of the Markdown pages under `pages` (the language spec)."""
    return {key for page in sorted(pages.rglob("*.md")) for key in CITED.findall(page.read_text(encoding="utf-8"))}


def catalogue_cited(claims: list[dict], sources: Path, out: Path, pages: Path) -> dict[str, str]:
    """`catalogue` with every source that the pages under `pages` cite added to the ones already listed, so each
    cited key has a heading. A key the pages cite that no claim has is an error. Example: after the spec is written,
    `catalogue_cited(claims, sources, ROOT / "docs/sources", ROOT / "docs/spec")`."""
    keys_path = out / "media-keys.json"
    existing = json.loads(keys_path.read_text(encoding="utf-8")) if keys_path.exists() else {}
    _, planned = plan_catalogue(claims, sources, existing)
    by_key = {key: sid for sid, key in planned.items()}
    cited = cited_keys(pages)
    unknown = sorted(cited - set(by_key) - {k for k in cited if source_keys.kind_of(k) == "code"})
    if unknown:
        raise SystemExit(f"{pages}: cited keys that no claim or catalogue entry has: {', '.join(unknown[:5])}")
    ids = {by_key[k] for k in cited if k in by_key}
    return catalogue(claims, sources, out, only=ids, pinned={sid: planned[sid] for sid in ids})


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--claims", type=Path, required=True)
    ap.add_argument("--sources", type=Path, required=True)
    ap.add_argument("--out", type=Path, default=ROOT / "docs/sources")
    ap.add_argument("--cited-in", type=Path, help="also list every source the pages under this folder cite")
    args = ap.parse_args()
    claims = claim_files.load_claims(args.claims, claim_files.load_dates(args.sources))
    keys = catalogue_cited(claims, args.sources, args.out, args.cited_in) if args.cited_in else catalogue(claims, args.sources, args.out)
    print(f"{len(keys)} keys", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
