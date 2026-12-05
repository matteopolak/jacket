"""The citation manifests of `docs/sources/citations/` and how a `Sources:` line is chosen from them.

A manifest is a JSON-lines file, one citation per line, sorted:

    {"declaration": "Basic.print", "key": "jblow-2015-05-08-replacing-printf-part-3", "locator": "1:55:48", "tier": "spoken", "date": "2015-05-08"}

  declaration  `Module.symbol` of a public standard-library declaration
  key          the source: a heading of the catalogue in `docs/sources`
  locator      `path:line` in a code source, `h:mm:ss` in a video, a line number or nothing in a post, the defined name in a spec
  tier         how much the source says, most important first: `spoken` (Jonathan Blow's own talks, streams and
               posts stating the behaviour), `screen` (the name on screen in his streams), `public` (other public
               videos and posts), `spec` (a published header or format document that defines the name), `code` (public
               repositories that use it)
  date         `YYYY-MM-DD` of the source (of a repository: its last push), or empty when unknown

There is one manifest per origin (`code.jsonl`, `claims.jsonl`, `ocr.jsonl`, `specs.jsonl`, `manual.jsonl`). They are the stored
sources of every `Sources:` line: `generate_sources.py` writes the lines from their union and nothing else.

A line lists at most `LIMIT` citations. Within a tier the newest source comes first, then the key, then the locator.
A source is listed once before any source is listed twice, so a line shows as many different sources as it can.
The choice depends only on the set of citations, never on the order they are read in.
"""
from __future__ import annotations

import json
from pathlib import Path
from typing import NamedTuple

from toolkit.repo import ROOT

DIRECTORY = ROOT / "docs/sources/citations"
LIMIT = 3
TIERS = ("spoken", "screen", "public", "spec", "code")
FIELDS = ("declaration", "key", "locator", "tier", "date")


class Cite(NamedTuple):
    declaration: str
    key: str
    locator: str
    tier: str
    date: str


def date_number(date: str) -> int:
    """`20200131` for `2020-01-31`, 0 for an unknown date, so that a larger number is newer."""
    digits = date.replace("-", "")
    return int(digits) if digits.isdigit() else 0


def rank(cite: Cite) -> tuple:
    """Sorts a citation before every less important one: tier, newest date, key, locator."""
    return (TIERS.index(cite.tier), -date_number(cite.date), cite.key, cite.locator)


def ranked(cites) -> list[Cite]:
    """The distinct citations, most important first (`rank`)."""
    return sorted(set(cites), key=rank)


def choose(cites, limit: int = LIMIT) -> list[Cite]:
    """Up to `limit` citations, in the order the line lists them: the best citation of each source first, and only
    when that leaves room, further citations of the sources already listed."""
    first, spare, seen = [], [], set()
    for cite in ranked(cites):
        (spare if cite.key in seen else first).append(cite)
        seen.add(cite.key)
    return ranked((first + spare)[:limit])


def sources_line(cites) -> str:
    """The doc comment line for `cites`: `// Sources: [@key, locator], [@key]`."""
    return "// Sources: " + ", ".join(f"[@{c.key}, {c.locator}]" if c.locator else f"[@{c.key}]" for c in cites)


def parse(text: str, where: str = "manifest") -> list[Cite]:
    """The citations of manifest `text`. A line that is not a complete row with a known tier is an error."""
    out = []
    for number, line in enumerate(text.splitlines(), 1):
        if not line.strip():
            continue
        try:
            row = json.loads(line)
        except json.JSONDecodeError as error:
            raise ValueError(f"{where}:{number}: not JSON ({error})") from error
        if not isinstance(row, dict) or set(row) != set(FIELDS) or not all(isinstance(v, str) for v in row.values()):
            raise ValueError(f"{where}:{number}: a row has exactly the string fields {', '.join(FIELDS)}")
        if row["tier"] not in TIERS:
            raise ValueError(f"{where}:{number}: tier `{row['tier']}` is not one of {', '.join(TIERS)}")
        if not row["declaration"] or not row["key"]:
            raise ValueError(f"{where}:{number}: a row needs a declaration and a key")
        out.append(Cite(*(row[f] for f in FIELDS)))
    return out


def render(cites) -> str:
    """The manifest text of `cites`: each citation once, sorted by declaration, key, locator, tier and date."""
    rows = sorted(set(cites))
    return "".join(json.dumps(dict(zip(FIELDS, c)), ensure_ascii=False) + "\n" for c in rows)


def noncanonical(where: str, text: str) -> list[str]:
    """`where` as a problem when `text` is not exactly what `render` writes for its rows."""
    return [] if render(parse(text, where)) == text else [f"{where}: rows are not sorted, unique and in the canonical form"]


def manifests(directory: Path = DIRECTORY) -> list[Path]:
    return sorted(directory.glob("*.jsonl"))


def load(directory: Path = DIRECTORY) -> list[Cite]:
    """Every citation of every manifest in `directory` (none when it does not exist)."""
    return [c for path in manifests(directory) for c in parse(path.read_text(encoding="utf-8"), path.name)]


def write(path: Path, cites) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(render(cites), encoding="utf-8", newline="")
