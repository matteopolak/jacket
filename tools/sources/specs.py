#!/usr/bin/env python3
"""Write `specs.jsonl` and `specs.md`: the standard library declarations that a published header or format document
defines under the same name.

    python3 tools/sources/specs.py --sdk "$(xcrun --show-sdk-path)"
    python3 tools/sources/specs.py --sdk "$(xcrun --show-sdk-path)" --check

`docs/sources/specs.json` lists the specs. A key starts with `spec-`; each entry names the header or document, who
publishes it, where to read it, and where it is found on a machine that has it:

    "spec-macos-sdk-mach-o-loader-h": {"title": "mach-o/loader.h", "publisher": "Apple, macOS SDK",
        "url": "https://github.com/apple-oss-distributions/xnu/blob/main/EXTERNAL_HEADERS/mach-o/loader.h",
        "root": "sdk", "file": "usr/include/mach-o/loader.h", "modules": ["executable_formats"]}

For each declaration of a listed module, the first spec (in file order) whose header holds the declaration's name as
an identifier, outside comments, becomes a citation: the key, the name as the location (`[@key, MH_MAGIC]`), tier
`spec`, no date. A declaration the header does not name is not cited. Nothing here is read from `jaic` or from
other Jai code; the header text is the whole input, and the rows only record that it was found.

A document that is not a header on a machine (a format specification, a web page of an API) has an entry with the
title, publisher and url only. A module's `// Format sources:` line cites it (docs/sources/README.md); no row of
`specs.jsonl` comes from it.

`--check` writes nothing and exits 1 when `specs.jsonl` or `specs.md` would change. The headers are not in the
repository: `--sdk` is the macOS SDK folder (`xcrun --show-sdk-path`).
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from sources import citations as cs
from sources import declarations
from toolkit.repo import ROOT

CONFIG = ROOT / "docs/sources/specs.json"
IDENTIFIER = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
ROOTS = ("sdk",)


def identifiers(text: str) -> set[str]:
    """The identifiers of C `text` outside comments."""
    text = re.sub(r"/\*.*?\*/", " ", text, flags=re.S)
    text = re.sub(r"//[^\n]*", " ", text)
    return set(IDENTIFIER.findall(text))


def citations(config: dict, rows: list[dict], read) -> list[cs.Cite]:
    """The citations of `rows` (public declarations) found in the headers `read(entry)` returns the text of."""
    found: list[cs.Cite] = []
    names = {key: identifiers(read(entry)) for key, entry in config.items() if "file" in entry}
    for row in rows:
        for key, entry in config.items():
            if key in names and row["module"] in entry["modules"] and row["symbol"] in names[key]:
                found.append(cs.Cite(f"{row['module']}.{row['symbol']}", key, row["symbol"], "spec", ""))
                break
    return found


def render_md(config: dict) -> str:
    out = ["# Specification sources", "",
           "Published headers and format documents whose names the standard library repeats, cited from doc comments as "
           "`[@spec-key, name]`: `name` is the identifier as the header defines it.", ""]
    for key in sorted(config):
        entry = config[key]
        out += [f"## {key}", "", f"{entry['title']}, {entry['publisher']}", "", entry["url"], ""]
    return "\n".join(out).rstrip("\n") + "\n"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--sdk", type=Path, required=True)
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args()
    config = json.loads(CONFIG.read_text(encoding="utf-8"))
    roots = {"sdk": args.sdk}

    def read(entry: dict) -> str:
        return (roots[entry["root"]] / entry["file"]).read_text(errors="replace", encoding="utf-8")

    cites = citations(config, declarations.public_declarations(), read)
    manifest = ROOT / "docs/sources/citations/specs.jsonl"
    catalogue = ROOT / "docs/sources/specs.md"
    text, md = cs.render(cites), render_md(config)
    if args.check:
        stale = (not manifest.exists() or manifest.read_text(encoding="utf-8") != text) or (not catalogue.exists() or catalogue.read_text(encoding="utf-8") != md)
        return 1 if stale else 0
    cs.write(manifest, cites)
    catalogue.write_text(md, encoding="utf-8")
    print(f"{len(cites)} citations from {len(config)} specs", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
