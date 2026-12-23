"""The public, hand-written declarations of the standard library, as `jaic -doc_gaps` lists them.

    from sources import declarations
    rows = declarations.public_declarations()
    rows[0]   # {"module": "Basic", "symbol": "print", "kind": "alias", "file": "stdlib/Basic/module.jai", "line": 61,
              #  "documented": True, "docs_file": "stdlib/Basic/module.jai", "docs_line": 61, ...}

Procedures, structs, enums and aliases at the top level of a module's files and its module parameters count (what
`check_stdlib_docs.py` calls public); `stdlib/Extensions` and generated bindings do not, nor what a recipe writes
to `bindings/any/Extensions/Bindings` when a module shares its names.
`docs_file` and `docs_line` name the declaration whose comment holds the docs: where a
`Sources:` line goes.
"""
from __future__ import annotations

from ci import check_stdlib_docs as gaps


def is_extension(module: str) -> bool:
    return module == "Extensions" or module.startswith("Extensions/")


def public_declarations(binary=None) -> list[dict]:
    """Every public declaration of the hand-written modules, with `module` (the folder under `stdlib/`)
    added to each `-doc_gaps` row. The module itself is not a row."""
    binary = binary or gaps.jaic_binary()
    rows = []
    for module in gaps.modules():
        name = module.as_posix()
        if is_extension(name):
            continue
        for row in gaps.gaps_of(binary, module):
            if row["kind"] != "module" and not row["file"].startswith("bindings/"):
                rows.append({**row, "module": name})
    return rows
