"""Which spec section each claim belongs to, and the hash of a section's claim set.

The section map is `sections.toml`: sections in matching order, each with regular expressions over the claim
subject (`subject`) and, as a second chance for claims no subject pattern took, over the claim sentence (`text`).
The first section that matches wins. `order` is the place in the outline. A section marked `internal` is not
written: it takes the claims about how the compiler is built, so that they do not land in a language section.
"""
from __future__ import annotations

import hashlib
import json
import re
import tomllib
from dataclasses import dataclass, field
from pathlib import Path

MAP_PATH = Path(__file__).with_name("sections.toml")

# claim kinds that feed the standard library's citations, not the language reference
STDLIB_KINDS = {"module_api"}
CONFIDENCE_RANK = {"high": 0, "medium": 1, "low": 2}


@dataclass(frozen=True)
class Section:
    id: str
    title: str
    scope: str
    order: int
    internal: bool = False
    subject: tuple[re.Pattern, ...] = field(default=())
    text: tuple[re.Pattern, ...] = field(default=())


def load_map(path: Path = MAP_PATH) -> list[Section]:
    """The sections in matching order. Ids must be unique and orders too."""
    raw = tomllib.loads(path.read_text())["section"]
    sections = [
        Section(
            id=row["id"],
            title=row["title"],
            scope=row["scope"],
            order=row["order"],
            internal=row.get("internal", False),
            subject=tuple(re.compile(p, re.I) for p in row.get("subject", [])),
            text=tuple(re.compile(p, re.I) for p in row.get("text", [])),
        )
        for row in raw
    ]
    for attribute in ("id", "order"):
        values = [getattr(s, attribute) for s in sections]
        if len(set(values)) != len(values):
            raise ValueError(f"{path.name}: duplicate section {attribute}")
    return sections


def outline(sections: list[Section]) -> list[Section]:
    return sorted(sections, key=lambda s: s.order)


def usable(claim: dict) -> str | None:
    """None when the claim may feed the language reference, else why not: `stdlib` (a module API claim), `low`
    (a low-confidence claim is never used on its own) or `unverified` (no quote)."""
    if claim["kind"] in STDLIB_KINDS:
        return "stdlib"
    if claim["confidence"] == "low":
        return "low"
    if not claim.get("quote"):
        return "unverified"
    return None


def section_of(claim: dict, sections: list[Section]) -> str | None:
    """The id of the first section whose subject pattern matches the claim, else the first whose text pattern does."""
    subject = claim["subject"]
    for section in sections:
        if any(p.search(subject) for p in section.subject):
            return section.id
    sentence = f"{subject} {claim['claim']}"
    for section in sections:
        if any(p.search(sentence) for p in section.text):
            return section.id
    return None


def assign(claims: list[dict], sections: list[Section]) -> tuple[dict[str, list[dict]], dict[str, list[dict]]]:
    """(claims by section id, claims left out by reason). Every claim lands in exactly one of them; a claim no
    section takes is left out as `unassigned`. An exact repeat (same source, span and sentence) is `duplicate`."""
    by_id = {s.id: s for s in sections}
    by_section: dict[str, list[dict]] = {s.id: [] for s in sections if not s.internal}
    left_out: dict[str, list[dict]] = {}
    seen: set[tuple] = set()
    for claim in claims:
        why = usable(claim)
        if why is None:
            fingerprint = (claim["cite"]["source_id"], claim["cite"].get("start"), claim["claim"])
            if fingerprint in seen:
                why = "duplicate"
            seen.add(fingerprint)
        if why is None:
            target = section_of(claim, sections)
            if target is None:
                why = "unassigned"
            elif by_id[target].internal:
                why = "implementation"
            else:
                by_section[target].append(claim)
                continue
        left_out.setdefault(why, []).append(claim)
    return by_section, left_out


def claim_view(claim: dict) -> dict:
    """The part of a claim that decides what the section says. Anything else in the file (chunk, quote, title,
    URL) cannot change the page, so it does not change the hash."""
    cite = claim["cite"]
    return {
        "id": claim["id"],
        "kind": claim["kind"],
        "subject": claim["subject"],
        "claim": claim["claim"],
        "code": claim.get("code"),
        "confidence": claim["confidence"],
        "source": claim["source_key"],
        "start": cite.get("start"),
        "end": cite.get("end"),
        "line": cite.get("line"),
        "date": cite.get("date"),
    }


def section_hash(claims: list[dict]) -> str:
    """Hash of a section's claim set, independent of the order the claims were read in."""
    views = sorted((claim_view(c) for c in claims), key=lambda v: v["id"])
    blob = json.dumps(views, sort_keys=True, ensure_ascii=False, separators=(",", ":"))
    return hashlib.sha256(blob.encode()).hexdigest()[:16]


def changed_sections(by_section: dict[str, list[dict]], state: dict[str, dict]) -> list[str]:
    """Ids of the sections that have claims and whose hash differs from the one in `state` (a section never
    written has none). A section that lost all its claims is not listed."""
    return [sid for sid, claims in by_section.items()
            if claims and state.get(sid, {}).get("hash") != section_hash(claims)]
