"""Read the extracted claims of public sources (videos, posts, written text) with dates filled in.

Claim files live outside the repository, one JSON object per line:

    <claims>/<category>/<source-id>.jsonl     (category is `written` for posts and text, `code` for public code)

A `code` claim comes from tools/spec/code_claims.py: `cite.source_id` is `<repository URL>@<commit>` (the id of
docs/sources/keys.json) and `cite.line` is `path:line` inside the repository at that commit.

The extractor appends to them while it runs, so this module only reads. A claim whose `cite.date` is empty gets
its date from `<sources>/inventory/media-dates.json` (`{video id: YYYY-MM-DD}`) by `cite.source_id`.
`rejects.jsonl` (claims whose quote failed verification) is never read.
"""
from __future__ import annotations

import json
from pathlib import Path

WRITTEN = "written"
CODE = "code"


def load_dates(sources: Path) -> dict[str, str]:
    """The upload date of each video id, or nothing when the file does not exist yet."""
    path = sources / "inventory/media-dates.json"
    return json.loads(path.read_text(encoding="utf-8")) if path.exists() else {}


def fill_date(claim: dict, dates: dict[str, str]) -> dict:
    """`claim` with `cite.date` taken from `dates` when the claim has none. Other fields are left alone."""
    cite = claim["cite"]
    if cite.get("date"):
        return claim
    found = dates.get(cite["source_id"])
    if not found:
        return claim
    return {**claim, "cite": {**cite, "date": found}}


def load_claims(claims_dir: Path, dates: dict[str, str]) -> list[dict]:
    """Every claim, sorted by (category, file, line) so that runs agree. Each gets a `category` key (the folder
    it was read from). A line that is not complete JSON, as one the extractor is still writing, is skipped."""
    out = []
    for path in sorted(claims_dir.glob("*/*.jsonl")):
        if path.name == "rejects.jsonl":
            continue
        for line in path.read_text(encoding="utf-8").splitlines():
            if not line.strip():
                continue
            try:
                claim = json.loads(line)
            except json.JSONDecodeError:
                continue
            out.append({**fill_date(claim, dates), "category": path.parent.name})
    return out
