#!/usr/bin/env python3
"""Build the citation catalogue in docs/sources from what public projects use of the standard library.

    python3 tools/sources/catalogue.py \\
        --references refs --audit audit --sources "$JACKET_SOURCES"

  refs     the output of tools/corpus/stdlib_references.py (`references.jsonl`);
  audit    the output of tools/sources/text_audit.py (`stdlib-corpus.jsonl`, `vendored-repos.json`);
  sources  the folder with `inventory/inventory-repos.jsonl` (forks, last push) and `repos/github`.

Repositories listed in `docs/sources/excluded-owners.tsv` (tools/sources/exclusions.py) and repositories that hold a
`jacket.toml` are never cited.

Writes, in `--out` (default `docs/sources`):

  keys.json       source id (`<repository URL>@<commit>`) to key (`owner/repo`, tools/sources/keys.py).
                  Append-only: an id keeps its key for good, nothing is renamed or removed.
  code.md         one `## owner/repo` entry per key, with the repository URL and the commit.
  citations/code.jsonl  the manifest of code citations (tools/sources/citations.py): per declaration
                  (`Module.symbol`) up to three uses, each `path:line` inside that repository at that commit,
                  with the repository's last push as its date. `generate_sources.py` writes the doc comment lines
                  from the manifests.

Running it again with the same inputs changes nothing.
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from sources import citations as manifests
from sources import declarations, exclusions, keys as source_keys, merge
from toolkit.repo import ROOT


def source_id(url: str, commit: str) -> str:
    return f"{merge.normalize_url(url)}@{commit}"


def assign_keys(existing: dict[str, str], ids) -> dict[str, str]:
    """`existing` plus a key (`owner/repo`) for each new id, in sorted order; the keys already given never change.
    Two commits of one repository would share a key, so the later one gets a suffix from its commit."""
    return source_keys.assign(existing, {sid: source_keys.code_key(sid.rsplit("@", 1)[0]) for sid in set(ids)})


def render_code_md(keys: dict[str, str]) -> str:
    out = ["# Code sources", "",
           "Public Jai code that uses the standard library, cited from doc comments as `[@owner/repo, path:line]`: "
           "`path:line` is inside the repository below at the commit below.", ""]
    for sid, key in sorted(keys.items(), key=lambda kv: kv[1]):
        url, commit = sid.rsplit("@", 1)
        out += [f"## {key}", "", url, "", f"Commit: {commit}", ""]
    return "\n".join(out).rstrip("\n") + "\n"


def load_jsonl(path: Path) -> list[dict]:
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]


def repository_info(sources: Path, root: Path):
    """`info(url)` for `merge`: (is a fork, last push) from the inventory and the corpus pins."""
    table: dict[str, tuple[bool, str]] = {}
    inventory = sources / "inventory/inventory-repos.jsonl"
    if inventory.exists():
        for row in load_jsonl(inventory):
            table[merge.normalize_url(row["url"])] = (bool(row["fork"]), row.get("pushed_at") or "")
    for pin in json.loads((root / "corpus/upstreams.json").read_text(encoding="utf-8"))["projects"]:
        url = merge.normalize_url("https://github.com/" + pin["repository"])
        fork, pushed = table.get(url, (False, ""))
        table[url] = (fork, pushed or pin.get("latest_jai_change", ""))
    return lambda url: table.get(merge.normalize_url(url), (False, ""))


def push_date(pushed: str) -> str:
    """`YYYY-MM-DD` of a push time, or nothing when it is not known."""
    return pushed[:10] if re.fullmatch(r"\d{4}-\d{2}-\d{2}.*", pushed or "") else ""


def build(selection: dict[tuple[str, str], list[merge.Cite]], keys_path: Path, info) -> tuple[dict[str, str], list[manifests.Cite]]:
    """The keys (existing ones kept) and the code citations of the manifest. `info(url)` is (is a fork, last push)."""
    existing = json.loads(keys_path.read_text(encoding="utf-8")) if keys_path.exists() else {}
    cites = [c for chosen in selection.values() for c in chosen]
    keys = assign_keys(existing, (source_id(c.url, c.commit) for c in cites))
    rows = [
        manifests.Cite(f"{module}.{name}", keys[source_id(c.url, c.commit)], f"{c.path}:{c.line}", "code", push_date(info(c.url)[1]))
        for (module, name), chosen in sorted(selection.items()) for c in chosen
    ]
    return keys, rows


def write_json(path: Path, data) -> None:
    path.write_text(json.dumps(data, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--references", type=Path, required=True)
    ap.add_argument("--audit", type=Path, required=True)
    ap.add_argument("--sources", type=Path, required=True)
    ap.add_argument("--out", type=Path, default=ROOT / "docs/sources")
    args = ap.parse_args()
    rows = declarations.public_declarations()
    universe = {(r["module"], r["symbol"]) for r in rows}
    vendored = {merge.normalize_url(v["url"]) for v in json.loads((args.audit / "vendored-repos.json").read_text(encoding="utf-8")).values()}
    repos = args.sources / "repos/github"
    toml = exclusions.with_jacket_toml(repos) if repos.exists() else []
    vendored = exclusions.Exclusions(exclusions.load_owners(), vendored | {merge.normalize_url(u) for u in toml})
    info = repository_info(args.sources, ROOT)
    selection = merge.merge(
        universe,
        load_jsonl(args.references / "references.jsonl"),
        load_jsonl(args.audit / "stdlib-corpus.jsonl"),
        info,
        vendored,
    )
    args.out.mkdir(parents=True, exist_ok=True)
    keys, cites = build(selection, args.out / "keys.json", info)
    ordered = dict(sorted(keys.items(), key=lambda kv: kv[1]))
    write_json(args.out / "keys.json", ordered)
    manifests.write(args.out / "citations/code.jsonl", cites)
    (args.out / "code.md").write_text(render_code_md(keys), encoding="utf-8")
    compiler = sum(1 for chosen in selection.values() if any(c.via == "compiler" for c in chosen))
    print(f"{len(universe)} public declarations, {len(selection)} cited ({compiler} with a compiler-resolved use, "
          f"{len(selection) - compiler} by the text audit only); {len(keys)} sources", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
