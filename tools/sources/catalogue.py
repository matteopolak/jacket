#!/usr/bin/env python3
"""Build the citation catalogue in docs/sources from what public projects use of the standard library.

    PYTHONPATH=tools python3 tools/sources/catalogue.py \\
        --references refs --audit audit --sources "$JACKET_SOURCES"

  refs     the output of tools/corpus/stdlib_references.py (`references.jsonl`);
  audit    the text audit (`stdlib-corpus.jsonl`, `vendored-repos.json`);
  sources  the folder with `inventory/inventory-repos.jsonl` (forks, last push).

Writes, in `--out` (default `docs/sources`):

  keys.json       source id (`<repository URL>@<commit>`) to key (`code-N`). Append-only: an id keeps its
                  number for good, a new id gets the next one, nothing is renumbered or removed.
  code.md         one `## code-N` entry per key, with the repository URL and the commit.
  citations.json  per declaration (`Module:name`), up to three `{key, path, line, via}`, where `path:line`
                  is a use inside that repository at that commit and `via` is `compiler` or `token`
                  (tools/sources/merge.py). `write_sources.py` copies them into the stdlib's doc comments.

Running it again with the same inputs changes nothing.
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

from sources import declarations, merge
from toolkit.repo import ROOT

KEY_PREFIX = "code-"


def source_id(url: str, commit: str) -> str:
    return f"{merge.normalize_url(url)}@{commit}"


def assign_keys(existing: dict[str, str], ids) -> dict[str, str]:
    """`existing` plus a key for each new id, in sorted order; the numbers already given never change."""
    keys = dict(existing)
    top = max((int(k.removeprefix(KEY_PREFIX)) for k in keys.values()), default=0)
    for new in sorted(set(ids) - set(keys)):
        top += 1
        keys[new] = f"{KEY_PREFIX}{top}"
    return keys


def render_code_md(keys: dict[str, str]) -> str:
    out = ["# Code sources", "",
           "Public Jai code that uses the standard library, cited from doc comments as `[@code-N, path:line]`: "
           "`path:line` is inside the repository below at the commit below.", ""]
    for sid, key in sorted(keys.items(), key=lambda kv: int(kv[1].removeprefix(KEY_PREFIX))):
        url, commit = sid.rsplit("@", 1)
        out += [f"## {key}", "", url, "", f"Commit: {commit}", ""]
    return "\n".join(out).rstrip("\n") + "\n"


def load_jsonl(path: Path) -> list[dict]:
    return [json.loads(line) for line in path.read_text().splitlines() if line.strip()]


def repository_info(sources: Path, root: Path):
    """`info(url)` for `merge`: (is a fork, last push) from the inventory and the corpus pins."""
    table: dict[str, tuple[bool, str]] = {}
    inventory = sources / "inventory/inventory-repos.jsonl"
    if inventory.exists():
        for row in load_jsonl(inventory):
            table[merge.normalize_url(row["url"])] = (bool(row["fork"]), row.get("pushed_at") or "")
    for pin in json.loads((root / "corpus/upstreams.json").read_text())["projects"]:
        url = merge.normalize_url("https://github.com/" + pin["repository"])
        fork, pushed = table.get(url, (False, ""))
        table[url] = (fork, pushed or pin.get("latest_jai_change", ""))
    return lambda url: table.get(merge.normalize_url(url), (False, ""))


def build(selection: dict[tuple[str, str], list[merge.Cite]], keys_path: Path) -> tuple[dict[str, str], dict[str, list[dict]]]:
    """The keys (existing ones kept) and the citations by `Module:name`."""
    existing = json.loads(keys_path.read_text()) if keys_path.exists() else {}
    cites = [c for chosen in selection.values() for c in chosen]
    keys = assign_keys(existing, (source_id(c.url, c.commit) for c in cites))
    citations = {
        f"{module}:{name}": [{"key": keys[source_id(c.url, c.commit)], "path": c.path, "line": c.line, "via": c.via} for c in chosen]
        for (module, name), chosen in sorted(selection.items())
    }
    return keys, citations


def write_json(path: Path, data) -> None:
    path.write_text(json.dumps(data, indent=1, ensure_ascii=False) + "\n")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--references", type=Path, required=True)
    ap.add_argument("--audit", type=Path, required=True)
    ap.add_argument("--sources", type=Path, required=True)
    ap.add_argument("--out", type=Path, default=ROOT / "docs/sources")
    args = ap.parse_args()
    rows = declarations.public_declarations()
    universe = {(r["module"], r["symbol"]) for r in rows}
    vendored = {merge.normalize_url(v["url"]) for v in json.loads((args.audit / "vendored-repos.json").read_text()).values()}
    selection = merge.merge(
        universe,
        load_jsonl(args.references / "references.jsonl"),
        load_jsonl(args.audit / "stdlib-corpus.jsonl"),
        repository_info(args.sources, ROOT),
        vendored,
    )
    args.out.mkdir(parents=True, exist_ok=True)
    keys, citations = build(selection, args.out / "keys.json")
    ordered = dict(sorted(keys.items(), key=lambda kv: int(kv[1].removeprefix(KEY_PREFIX))))
    write_json(args.out / "keys.json", ordered)
    write_json(args.out / "citations.json", citations)
    (args.out / "code.md").write_text(render_code_md(keys))
    compiler = sum(1 for chosen in selection.values() if any(c.via == "compiler" for c in chosen))
    print(f"{len(universe)} public declarations, {len(selection)} cited ({compiler} with a compiler-resolved use, "
          f"{len(selection) - compiler} by the text audit only); {len(keys)} sources", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
