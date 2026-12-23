"""The imports of the generated declarations that name the Windows API.

A generated file that uses the Windows declarations imports the whole of them (`#import "Windows"`, or the umbrella
`internal/bindings/windows-api`), which makes every program that loads it parse all twelve parts. `narrow` replaces that
import with the parts that declare the names the file uses, read from the file's text.
"""

import re

import part_imports
from toolkit.repo import ROOT

PARTS = ROOT / "stdlib/internal/bindings/windows-api"
PREFIX = "internal/bindings/windows-api"
WHOLE = re.compile(rf'^([ \t]*)#import "(?:Windows|{PREFIX})";[ \t]*\n', re.M)
# An import with nothing to replace it, and the blank line that would be left after the `{` or another blank line.
DROPPED = re.compile(rf'(?:(?<=\{{\n)|(?<=\n\n))[ \t]*#import "(?:Windows|{PREFIX})";[ \t]*\n\n?|' + WHOLE.pattern, re.M)
EMPTY_BLOCK = re.compile(r"^[ \t]*#if [^\n{]*\{\n[ \t]*\}\n(?![ \t]*else)", re.M)
# The order the umbrella module imports the parts in.
# An `#if` that held only the import and has an `else`, which the formatter writes on one line.
EMPTY_BRANCH = re.compile(r"^([ \t]*#if [^\n{]*)\{\n[ \t]*\} else ", re.M)
ORDER = re.compile(r'#import "' + PREFIX + r'/([\w-]+)"')


def owners():
    """{name: part} for each name a part of the Windows declarations exports, from the text of its files."""
    found = {}
    for folder in sorted(PARTS.iterdir()):
        if not folder.is_dir():
            continue
        for file in sorted(folder.rglob("*.jai")):
            if file.name == "module.jai":
                continue
            for name in part_imports.definitions(file.read_text(encoding="utf-8")):
                if found.setdefault(name, folder.name) != folder.name:
                    raise ValueError(f"{name} is declared in {found[name]} and in {folder.name}")
    return found


def parts_used(text, owner):
    """The parts of `owner` ({name: part}) that declare a name `text` uses and does not declare itself, in the order
    of the umbrella module."""
    anywhere, _, used = part_imports.scan(text)
    needed = {owner[name] for name in used - anywhere if name in owner}
    order = ORDER.findall((PARTS / "module.jai").read_text(encoding="utf-8"))
    return [part for part in order if part in needed]


def narrow(text, owner=None):
    """`text` with each import of the whole Windows API replaced by the imports of the parts it uses, with the same
    indent. A block that held nothing else is dropped.

    >>> narrow('#import "Windows";\\nf :: (h: HANDLE) {}\\n', {'HANDLE': 'types'})
    '#import "internal/bindings/windows-api/types";\\nf :: (h: HANDLE) {}\\n'
    """
    if not WHOLE.search(text):
        return text

    needed = parts_used(WHOLE.sub("", text), owner if owner is not None else owners())

    if not needed:
        return EMPTY_BRANCH.sub(r"\1{} else ", EMPTY_BLOCK.sub("", DROPPED.sub("", text)))

    return WHOLE.sub(lambda found: "".join(f'{found.group(1)}#import "{PREFIX}/{part}";\n' for part in needed), text)
