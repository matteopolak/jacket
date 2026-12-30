#!/usr/bin/env python3
"""Write the list of C and C++ libraries in docs/tools/c-libraries.md from their recipes.

    python3 tools/generators/generate_library_docs.py [--check]

Two parts of the page come from `tools/bindings/recipes/*.toml`: the table of libraries and the line that starts with
`These build for the web:`. The rest is written by hand. The table is found by its header row and the line by its start,
not by markers, because `jacket doc` shows an HTML comment as text.
"""

import argparse
import re
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT
import tomllib

OUTPUTS = ["docs/tools/c-libraries.md"]
RECIPES = "tools/bindings/recipes"

HEADER = "| Library | Import name | What it is | Builds for |\n| --- | --- | --- | --- |\n"
WEB = "These build for the web: "
# A recipe's `systems` as the page names them, in the order it lists them.
SYSTEMS = {"macos": "macOS", "linux": "Linux", "windows": "Windows", "ios": "iOS", "android": "Android", "wasm": "Web"}
# What a recipe with no `systems` builds for (`Recipe` in crates/jacket/src/recipe/format.rs).
DEFAULT_SYSTEMS = ["macos", "linux", "windows"]


def recipes(folder):
    """(name, recipe) for each recipe file, by name."""
    found = [(path.stem, tomllib.loads(path.read_text(encoding="utf-8"))) for path in folder.glob("*.toml")]
    if not found:
        raise SystemExit(f"no recipes in {folder}")
    return sorted(found)


def systems(name, recipe):
    """The systems of a recipe, in the page's order."""
    listed = recipe.get("systems", DEFAULT_SYSTEMS)
    unknown = sorted(set(listed) - set(SYSTEMS))
    if unknown:
        raise SystemExit(f"{name}: name the system {', '.join(unknown)} in SYSTEMS")
    return [system for system in SYSTEMS if system in listed]


def cell(text):
    return text.replace("|", "\\|")


def table(found):
    rows = []
    for name, recipe in found:
        builds_for = ", ".join(SYSTEMS[system] for system in systems(name, recipe))
        rows.append(f"| [`{name}`]({recipe['source']['repository']}) | `{recipe['module']}` | {cell(recipe['description'])} | {builds_for} |\n")
    return HEADER + "".join(rows)


def web_line(found):
    names = [f"`{name}`" for name, recipe in found if "wasm" in systems(name, recipe)]
    listed = ", ".join(names[:-1]) + (" and " if len(names) > 1 else "") + names[-1] if names else "none yet"
    return f"{WEB}{listed}.\n"


def render(text, found):
    """`text` with its table and its web line written again."""
    for pattern, new in ((re.escape(HEADER) + r"(?:\|.*\n)*", table(found)), (rf"^{re.escape(WEB)}.*\n", web_line(found))):
        text, count = re.subn(pattern, lambda _, new=new: new, text, flags=re.M)
        if count != 1:
            raise SystemExit(f"{OUTPUTS[0]}: expected one part that starts with {new.splitlines()[0]!r}, found {count}")
    return text


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--check", action="store_true", help="fail if the page differs instead of writing it")
    args = parser.parse_args()
    path = ROOT / OUTPUTS[0]
    text = path.read_text(encoding="utf-8")
    new = render(text, recipes(ROOT / RECIPES))
    if new == text:
        return 0
    if args.check:
        print(f"{OUTPUTS[0]} is stale: run python3 tools/generators/generate_library_docs.py", file=sys.stderr)
        return 1
    path.write_text(new, encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
