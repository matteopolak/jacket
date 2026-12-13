"""The standard library pages of tools/wiki/sync.py: modules, their groups, and one page per module from `jaic -doc_model`."""

import json
import os
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path

from wiki_markdown import demote_headings, first_paragraph, first_sentence, page_name

SOURCES_LINE = re.compile(r"^\s*(?:Format s|S)ources:")
KINDS = [
    ("Types", {"struct", "enum", "enum_flags", "union", "type"}),
    ("Constants", {"constant"}),
    ("Procedures", {"procedure"}),
]
SKIPPED_FOLDERS = {"internal", "tests"}


@dataclass(frozen=True)
class Module:
    id: str  # `Basic`, `Extensions/Json`: the name `#import` takes
    path: str  # `stdlib/Basic`, the folder from the repository root
    category: str
    group: str

    @property
    def page(self) -> str:
        return page_name("Stdlib", self.id)


def pattern(glob: str) -> re.Pattern[str]:
    """A `[doc]` module pattern as a regular expression: `*` stays in a folder name, `**` goes through folders."""
    out = []
    for part in re.split(r"(\*\*|\*)", glob):
        out.append(".*" if part == "**" else "[^/]*" if part == "*" else re.escape(part))
    return re.compile("".join(out) + r"\Z")


def last_match(entries: list[dict], path: str) -> str | None:
    """The name of the last of `entries` (`[[doc.category]]` or `[[doc.group]]`) with a pattern that matches `path`."""
    found = None
    for entry in entries:
        if any(pattern(glob).match(path) for glob in entry["modules"]):
            found = entry["name"]
    return found


def module_folders(root: Path, library: str) -> list[str]:
    """The folders of `library` that have a `module.jai`, as repository paths, minus `internal/` and `tests/` ones."""
    found = []
    for file in sorted((root / library).rglob("module.jai")):
        folder = file.parent.relative_to(root)
        if SKIPPED_FOLDERS.isdisjoint(folder.parts[1:]):
            found.append(folder.as_posix())
    return found


def modules(root: Path, doc: dict) -> list[Module]:
    """Every documented module with its category and group, in the order of `[[doc.category]]`, `[[doc.group]]`, then name.

    A module is in the last category and the last group whose patterns match it; one with no group is an error,
    as it is for `jacket doc --check`.
    """
    library = doc.get("path", "stdlib")
    found = []
    for folder in module_folders(root, library):
        group = last_match(doc["group"], folder)
        if group is None:
            raise SystemExit(f"jacket.toml: no [[doc.group]] has the module {folder}")
        category = last_match(doc.get("category", []), folder) or ""
        found.append(Module(folder[len(library) + 1 :], folder, category, group))
    group_order = [group["name"] for group in doc["group"]]
    category_order = [category["name"] for category in doc.get("category", [])]
    return sorted(found, key=lambda m: (category_order.index(m.category) if m.category else len(category_order), group_order.index(m.group), m.id.casefold()))


def read_models(jaic: Path, root: Path, found: list[Module], jobs: int = 4) -> dict[str, dict]:
    """`jaic -doc_model` of every module, by module id."""
    if not jaic.is_file():
        raise SystemExit(f"{jaic} is not there: build jaic (`cargo build --release -p jaic-cli`) or pass --jaic PATH")
    env = {**os.environ, "JAIC_STDLIB": str(root / "stdlib")}

    def one(module: Module) -> tuple[str, dict]:
        run = subprocess.run([str(jaic), "-doc_model", module.path], cwd=root, env=env, capture_output=True, text=True, encoding="utf-8")
        if run.returncode:
            sys.stderr.write(run.stderr)
            raise SystemExit(f"jaic -doc_model {module.path} failed with status {run.returncode}")
        return module.id, json.loads(run.stdout)

    with ThreadPoolExecutor(max_workers=jobs) as pool:
        return dict(pool.map(one, found))


def clean_docs(text: str) -> str:
    """A doc comment without its `Sources:` lines, which the wiki does not repeat."""
    kept = []
    fenced = False
    for line in text.split("\n"):
        if line.lstrip().startswith(("```", "~~~")):
            fenced = not fenced
        if not fenced and SOURCES_LINE.match(line):
            continue
        kept.append(line)
    return "\n".join(kept).strip()


def item_docs(item: dict) -> str:
    """What an item's doc comment says: its own, else the first overload's that has one."""
    for text in [item["docs"], *(overload["docs"] for overload in item["overloads"])]:
        text = clean_docs(text)
        if text:
            return text
    return ""


def summary(item: dict) -> str:
    return first_sentence(first_paragraph(item_docs(item)))


def module_summary(model: dict) -> str:
    return first_sentence(first_paragraph(clean_docs(model["docs"])))


def cell(text: str) -> str:
    """`text` as the content of a table cell."""
    return " ".join(text.split()).replace("|", "\\|")


def public_items(model: dict) -> list[dict]:
    return [item for item in model["items"] if not item.get("private") and not item["scope"]]


def module_page(module: Module, model: dict, site: str, resolve) -> str:
    """The wiki page of one module: its doc comment, parameters and the public declarations with a summary each.

    `resolve(text)` turns the doc comment's `jaidoc:` links into wiki links.
    """
    out = [
        f"# {module.id}",
        "",
        f"> **API reference:** [{module.id} on the docs site]({site}/api/{module.id}) has every declaration with its signature, examples and source link.",
        "",
    ]
    docs = clean_docs(model["docs"])
    if docs:
        out += [resolve(demote_headings(docs, 2)), ""]
    if model["implicit"]:
        out += ["Every program imports this module; there is no `#import` line to write.", ""]
    else:
        out += ["## Import", "", "```jai", f'#import "{module.id}";', "```", ""]
    if model["parameters"]:
        out += ["## Parameters", "", "| Parameter | Default | Meaning |", "| --- | --- | --- |"]
        for p in model["parameters"]:
            default = f"`{p['default']}`" if p["default"] else ""
            out.append(f"| `{p['name']}` | {cell(default)} | {cell(resolve(p['doc']))} |")
        out.append("")
    items = public_items(model)
    listed = 0
    for heading, kinds in KINDS:
        chosen = sorted((i for i in items if i["kind"] in kinds and item_docs(i)), key=lambda i: i["name"].casefold())
        if not chosen:
            continue
        listed += len(chosen)
        out += [f"## {heading}", "", "| Name | Summary |", "| --- | --- |"]
        for item in chosen:
            flag = " (experimental)" if item["experimental"] else ""
            out.append(f"| `{item['name']}` | {cell(resolve(summary(item)))}{flag} |")
        out.append("")
    bare = len(items) - listed
    if bare:
        out += [f"The docs site also lists {bare} {'declaration that has' if bare == 1 else 'declarations that have'} no description.", ""]
    return "\n".join(out).rstrip("\n") + "\n"
