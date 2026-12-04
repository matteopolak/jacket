#!/usr/bin/env python3
"""Cite videos and posts in the doc comments of public declarations that have no `Sources:` line yet.

    PYTHONPATH=tools python3 tools/sources/apply_pairs.py --sources "$JACKET_SOURCES" --dry-run
    PYTHONPATH=tools python3 tools/sources/apply_pairs.py --sources "$JACKET_SOURCES"

Input, in the sources folder:

  pairing/out/verified.jsonl   one `{claim, declaration, keep, why}` per line: a claim id, the declaration
                               (`Module.symbol`) it was paired with, and whether a second check kept the pair.
                               Only `keep: true` lines count. `--pairs pairs.jsonl --unverified` reads the
                               unchecked pairs instead, where a line without `keep` counts.
  claims/**/*.jsonl            the extracted claims (tools/sources/claims.py).

A declaration (or several that share one doc comment) with no `Sources:` line gets one with up to three
sources: different sources first, then the newest. Each is `[@key, h:mm:ss]`, the time the claim starts in the
video, or `[@key]` or `[@key, line]` for a post. A source that is not in the catalogue yet (`docs/sources`) is
added to it first, with the key `keys.py` gives it. A declaration that already has a `Sources:` line is left
alone, so running it again changes nothing, and so is a declaration without a doc comment.

`--dry-run` writes nothing and prints what it would do.
"""
from __future__ import annotations

import argparse
import json
import sys
from collections import defaultdict
from pathlib import Path

from ci import check_stdlib_sources as checks
from sources import claims as claim_files
from sources import declarations, media, write_sources
from toolkit.repo import ROOT

LIMIT = 3
VERIFIED = Path("pairing/out/verified.jsonl")


def load_pairs(path: Path, verified: bool = True) -> list[tuple[str, str]]:
    """The `(claim id, declaration id)` of each kept pair, in file order, each once. With `verified`, a line is
    kept only when its `keep` is true; otherwise a line without `keep` counts, and `keep: false` still does not."""
    pairs, seen = [], set()
    for line in path.read_text().splitlines():
        if not line.strip():
            continue
        try:
            row = json.loads(line)
        except json.JSONDecodeError:
            continue
        keep = row.get("keep") is True if verified else row.get("keep", True) is not False
        pair = (row.get("claim"), row.get("declaration"))
        if keep and all(isinstance(p, str) and p for p in pair) and pair not in seen:
            seen.add(pair)
            pairs.append(pair)
    return pairs


def timestamp(cite: dict) -> str | None:
    """`h:mm:ss` of the start of a claim, from `start_s` or else `start`."""
    if cite.get("start_s") is not None:
        seconds = int(cite["start_s"])
    elif cite.get("start"):
        parts = [int(p) for p in str(cite["start"]).split(":")]
        seconds = 0
        for part in parts:
            seconds = seconds * 60 + part
    else:
        return None
    return f"{seconds // 3600}:{seconds % 3600 // 60:02}:{seconds % 60:02}"


def locator(claim: dict) -> str | None:
    """What follows the key in a citation of `claim`: the start time of a video claim, the line of a post claim
    or nothing for a post. None for a video claim that has no time (it cannot be cited)."""
    cite = claim["cite"]
    if claim["category"] == claim_files.WRITTEN:
        return str(cite["line"]) if cite.get("line") else ""
    return timestamp(cite)


def order_key(claim: dict) -> tuple[float, str]:
    return (claim["cite"].get("start_s") or 0.0, claim.get("id", ""))


def choose(candidates: list[dict], dates: dict[str, str], limit: int = LIMIT) -> list[dict]:
    """Up to `limit` claims to cite: the earliest claim of each source, the sources with the newest date first
    (an unknown date last, ties by source id); only when that leaves room, further claims of the same sources
    in the same order. A claim with no usable locator is never chosen, and nor is one twice."""
    by_source: dict[str, list[dict]] = defaultdict(list)
    for claim in sorted(candidates, key=order_key):
        if locator(claim) is not None:
            by_source[media.source_id(claim)].append(claim)
    sources = sorted(sorted(by_source), key=lambda sid: dates.get(sid, ""), reverse=True)
    chosen = [by_source[sid][0] for sid in sources][:limit]
    spare = [claim for sid in sources for claim in by_source[sid][1:]]
    seen = {(media.source_id(c), locator(c)) for c in chosen}
    for claim in spare:
        if len(chosen) >= limit:
            break
        mark = (media.source_id(claim), locator(claim))
        if mark not in seen:
            seen.add(mark)
            chosen.append(claim)
    return chosen


def sites_without_sources(rows: list[dict], root: Path) -> tuple[dict[tuple[str, int], set[str]], int]:
    """The `(docs_file, docs_line)` of each documented declaration whose comment has no `Sources:` line, with the
    declaration ids (`Module.symbol`) that share it, and how many declarations have no doc comment at all."""
    lines: dict[str, list[str]] = {}
    found: dict[tuple[str, int], set[str]] = defaultdict(set)
    undocumented = 0
    for row in rows:
        if not row["documented"]:
            undocumented += 1
            continue
        text = lines.setdefault(row["docs_file"], (root / row["docs_file"]).read_text(errors="replace").splitlines())
        if not checks.has_sources(text, row["docs_line"]):
            found[(row["docs_file"], row["docs_line"])].add(f"{row['module']}.{row['symbol']}")
    return found, undocumented


def citation(key: str, where: str) -> str:
    return f"[@{key}, {where}]" if where else f"[@{key}]"


def run(rows: list[dict], pairs: list[tuple[str, str]], claims: list[dict], sources: Path, out: Path, root: Path,
        write: bool) -> dict:
    """Plan, and with `write` apply, the new `Sources:` lines; returns the summary counts."""
    by_id: dict[str, dict] = {}
    for claim in claims:
        by_id.setdefault(claim.get("id", ""), claim)
    by_declaration: dict[str, list[dict]] = defaultdict(list)
    unknown_claims = 0
    for claim_id, declaration in pairs:
        if claim_id in by_id:
            by_declaration[declaration].append(by_id[claim_id])
        else:
            unknown_claims += 1
    declared = {f"{row['module']}.{row['symbol']}" for row in rows}
    sites, undocumented = sites_without_sources(rows, root)
    dates = {sid: entry["date"] for sid, entry in media.entries(claims, {}).items()}
    picked: dict[tuple[str, int], list[dict]] = {}
    for site, names in sorted(sites.items()):
        candidates = [c for name in sorted(names) for c in by_declaration.get(name, [])]
        chosen = choose(candidates, dates)
        if chosen:
            picked[site] = chosen
    wanted = {media.source_id(c) for chosen in picked.values() for c in chosen}
    keys_path = out / "media-keys.json"
    existing = json.loads(keys_path.read_text()) if keys_path.exists() else {}
    new_sources = sorted(wanted - set(existing))
    if write:
        keys = media.catalogue(claims, sources, out, only=wanted)
    else:
        _, keys = media.plan_catalogue(claims, sources, existing, only=wanted)
    by_file: dict[str, dict[int, str]] = defaultdict(dict)
    for (file, line), chosen in picked.items():
        by_file[file][line] = "// Sources: " + ", ".join(citation(keys[media.source_id(c)], locator(c)) for c in chosen)
    added = 0
    files = 0
    for file, edits in sorted(by_file.items()):
        path = root / file
        before = path.read_text(encoding="utf-8").splitlines(keepends=True)
        after, done = write_sources.apply(before, edits)
        added += done["added"]
        if after != before:
            files += 1
            if write:
                path.write_text("".join(after), encoding="utf-8", newline="")
    paired = {d for d in by_declaration}
    return {
        "pairs kept": len(pairs),
        "pairs whose claim is not in the claims": unknown_claims,
        "pairs whose declaration is not public": len(paired - declared),
        "declarations paired": len(paired & declared),
        "doc comments without a Sources line": len(sites),
        "declarations without a doc comment": undocumented,
        "Sources lines added": added,
        "files changed": files,
        "sources added to the catalogue": len(new_sources),
        "sources cited": len(wanted),
    }


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--sources", type=Path, required=True, help="the sources folder (claims, pairing)")
    ap.add_argument("--pairs", type=Path, help=f"the pairs file (default: <sources>/{VERIFIED})")
    ap.add_argument("--unverified", action="store_true", help="count a pairs line that has no `keep` (for pairs.jsonl)")
    ap.add_argument("--dry-run", action="store_true", help="change nothing and print the summary")
    ap.add_argument("--out", type=Path, default=ROOT / "docs/sources")
    args = ap.parse_args()
    path = args.pairs or args.sources / VERIFIED
    if not path.exists():
        print(f"{path} does not exist", file=sys.stderr)
        return 1
    pairs = load_pairs(path, verified=not args.unverified)
    claims = claim_files.load_claims(args.sources / "claims", claim_files.load_dates(args.sources))
    summary = run(declarations.public_declarations(), pairs, claims, args.sources, args.out, ROOT, write=not args.dry_run)
    for name, count in summary.items():
        print(f"{count:6}  {name}")
    if args.dry_run:
        print("dry run: nothing was written")
    return 0


if __name__ == "__main__":
    sys.exit(main())
