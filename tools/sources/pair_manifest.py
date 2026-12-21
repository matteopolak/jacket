#!/usr/bin/env python3
"""Write the manifests of verified claim pairs and on-screen hits: `claims.jsonl` and `ocr.jsonl` in docs/sources/citations.

    python3 tools/sources/pair_manifest.py --sources "$JACKET_SOURCES" --dry-run
    python3 tools/sources/pair_manifest.py --sources "$JACKET_SOURCES"
    python3 tools/sources/generate_sources.py

Input, in the sources folder:

  pairing/out/verified.jsonl    one `{claim, declaration, keep, why}` per line: a claim id, the declaration
                                (`Module.symbol`) it was paired with, and whether a second check kept the pair.
                                Only `keep: true` lines count. `--unverified` counts a line without `keep` too.
  pairing/out/ocr-pairs.jsonl   the same for names read on screen, with `lang`, `lang_why` and `id`. A hit marked
                                `lang: "cpp?"` counts only when the pane it was read in scores more Jai than C++.
  pairing/out/ocr-flags.json    `{hit id: {note}}`: a flagged hit never counts.
  claims/**/*.jsonl             the extracted claims (tools/sources/claims.py); `ocr_cite_adapt.py` writes the
                                claims of the on-screen hits.

Every pair that can be cited becomes a row of a manifest, whatever the declaration cites already: a claim that is a
name on screen (`cite.source` is `ocr`) goes to `ocr.jsonl` with the tier `screen`, any other to `claims.jsonl` with
the tier `spoken` when the source is Jonathan Blow's own talk, stream or post and `public` otherwise. The location
is `h:mm:ss`, the time the claim starts in the video, or the line of a post (nothing when it has none); a video claim
without a time cannot be cited. A source that is not in the catalogue yet is added to it with the key `keys.py` gives
it. The manifests are written whole from the inputs, so running it again changes nothing.
`generate_sources.py` writes the doc comment lines from them.

`--dry-run` writes nothing and prints what it would do.
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from collections import defaultdict
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from sources import citations as cs
from sources import claims as claim_files
from sources import declarations, media
from toolkit.repo import ROOT

PAIRS = (Path("pairing/out/verified.jsonl"), Path("pairing/out/ocr-pairs.jsonl"))
FLAGS = Path("pairing/out/ocr-flags.json")
# Claim folders holding Jonathan Blow's own streams and talks (the archive repeats his streams).
OWN_CATEGORIES = {"jblow-streams", "jblow-talks", "stream-archives"}
OWN_POST_SOURCES = {"x-jblow"}
OWN_AUTHORS = {"jonathan_blow", "jonblow", "jblow"}
SCORES = re.compile(r"C\+\+ (\d+) vs Jai (\d+)")


def language_ok(row: dict) -> bool:
    """Whether a pair row passes its language check: any row that is not `lang: "cpp?"`, and a `cpp?` one only when its
    pane scores more Jai than C++ (`lang_why` is `pane scores C++ 8 vs Jai 14`)."""
    if row.get("lang") != "cpp?":
        return True
    found = SCORES.search(row.get("lang_why") or "")
    return bool(found) and int(found.group(2)) > int(found.group(1))


def hit_passes(row: dict) -> bool:
    """Whether a pair row counts: a second check kept it and its language check passed."""
    return row.get("keep") is True and language_ok(row)


def load_pairs(path: Path, verified: bool = True, flagged: set[str] = frozenset()) -> list[tuple[str, str]]:
    """The `(claim id, declaration id)` of each kept pair, in file order, each once. With `verified`, a line is
    kept only when its `keep` is true; otherwise a line without `keep` counts, and `keep: false` still does not.
    A line whose `id` is in `flagged`, or that fails its language check, never counts."""
    pairs, seen = [], set()
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        try:
            row = json.loads(line)
        except json.JSONDecodeError:
            continue
        keep = row.get("keep") is True if verified else row.get("keep", True) is not False
        pair = (row.get("claim"), row.get("declaration"))
        if keep and language_ok(row) and row.get("id") not in flagged and all(isinstance(p, str) and p for p in pair) and pair not in seen:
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


def on_screen(claim: dict) -> bool:
    return claim["cite"].get("source") == "ocr" or claim.get("kind") == "ocr_on_screen"


def origin_of(claim: dict) -> str:
    """The manifest a claim's citation belongs to: `ocr` for a name on screen, else `claims`."""
    return "ocr" if on_screen(claim) else "claims"


def tier_of(claim: dict) -> str:
    """`screen` for a name on screen; `spoken` for Jonathan Blow's own talks, streams and posts; `public` for the rest."""
    if on_screen(claim):
        return "screen"
    cite = claim["cite"]
    if claim["category"] == claim_files.WRITTEN:
        own = cite.get("source") in OWN_POST_SOURCES or (cite.get("author") or "").lower() in OWN_AUTHORS
    else:
        own = claim["category"] in OWN_CATEGORIES
    return "spoken" if own else "public"


def run(rows: list[dict], pairs: list[tuple[str, str]], claims: list[dict], sources: Path, out: Path, write: bool) -> dict:
    """The manifest rows of `pairs`, and with `write` the manifests and the catalogue pages; returns the summary counts."""
    by_id: dict[str, dict] = {}
    for claim in claims:
        by_id.setdefault(claim.get("id", ""), claim)
    declared = {f"{row['module']}.{row['symbol']}" for row in rows}
    found: list[tuple[str, dict, str]] = []
    unknown_claims = untimed = not_public = 0
    for claim_id, declaration in pairs:
        claim = by_id.get(claim_id)
        if claim is None:
            unknown_claims += 1
        elif declaration not in declared:
            not_public += 1
        elif (where := locator(claim)) is None:
            untimed += 1
        else:
            found.append((declaration, claim, where))
    dates = {sid: entry["date"] for sid, entry in media.entries(claims, {}).items()}
    wanted = {media.source_id(claim) for _, claim, _ in found}
    keys_path = out / "media-keys.json"
    existing = json.loads(keys_path.read_text(encoding="utf-8")) if keys_path.exists() else {}
    if write:
        keys = media.catalogue(claims, sources, out, only=wanted)
    else:
        _, keys = media.plan_catalogue(claims, sources, existing, only=wanted)
    by_origin: dict[str, list[cs.Cite]] = defaultdict(list)
    for declaration, claim, where in found:
        sid = media.source_id(claim)
        by_origin[origin_of(claim)].append(cs.Cite(declaration, keys[sid], where, tier_of(claim), dates.get(sid, "")))
    if write:
        for origin in ("claims", "ocr"):
            path = out / "citations" / f"{origin}.jsonl"
            if by_origin[origin]:
                cs.write(path, by_origin[origin])
            elif path.exists():
                path.unlink()
    return {
        "pairs kept": len(pairs),
        "pairs whose claim is not in the claims": unknown_claims,
        "pairs whose declaration is not public": not_public,
        "claims without a place": untimed,
        "rows": sum(len(set(v)) for v in by_origin.values()),
        "rows of claims.jsonl": len(set(by_origin["claims"])),
        "rows of ocr.jsonl": len(set(by_origin["ocr"])),
        "sources added to the catalogue": len(wanted - set(existing)),
        "sources cited": len(wanted),
    }


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--sources", type=Path, required=True, help="the sources folder (claims, pairing)")
    ap.add_argument("--pairs", type=Path, action="append", help=f"a pairs file (default: <sources>/{' and <sources>/'.join(map(str, PAIRS))})")
    ap.add_argument("--unverified", action="store_true", help="count a pairs line that has no `keep` (for pairs.jsonl)")
    ap.add_argument("--dry-run", action="store_true", help="change nothing and print the summary")
    ap.add_argument("--out", type=Path, default=ROOT / "docs/sources")
    args = ap.parse_args()
    paths = args.pairs or [args.sources / p for p in PAIRS]
    missing = [p for p in paths if not p.exists()]
    if missing:
        print(f"{missing[0]} does not exist", file=sys.stderr)
        return 1
    flags = args.sources / FLAGS
    flagged = set(json.loads(flags.read_text(encoding="utf-8"))) if flags.exists() else set()
    pairs = list(dict.fromkeys(p for path in paths for p in load_pairs(path, verified=not args.unverified, flagged=flagged)))
    claims = claim_files.load_claims(args.sources / "claims", claim_files.load_dates(args.sources))
    summary = run(declarations.public_declarations(), pairs, claims, args.sources, args.out, write=not args.dry_run)
    for name, count in summary.items():
        print(f"{count:6}  {name}")
    if args.dry_run:
        print("dry run: nothing was written")
    return 0


if __name__ == "__main__":
    sys.exit(main())
