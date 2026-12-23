"""The licence notices a source keeps in comments rather than in a licence file, gathered for `licenses/`.

Which files hold them is the `source.notices` list of the source's recipe (`tools/bindings/recipes/<source>.toml`),
and the text is what `jacket` writes for the same list (`crates/jacket/src/recipe/notices.rs`).
"""

import re
import tomllib
from pathlib import Path

from toolkit.repo import ROOT

RECIPES = ROOT / "tools" / "bindings" / "recipes"
FILE = "THIRD-PARTY-NOTICES.txt"

# A block comment, a run of lines holding only `//` comments, or a literal, which hides the comment marks in it.
TOKEN = re.compile(
    r"""(?P<block>/\*.*?\*/)|(?P<line>//[^\n]*(?:\n[^\S\n]*//[^\n]*)*)|"(?:\\.|[^"\\\n])*"?|'(?:\\.|[^'\\\n])*'?""",
    re.DOTALL,
)


def listed(source: str) -> list[str]:
    """The notice entries of the recipe named `source`; none when there is no such recipe.

    >>> listed("imgui"), listed("no-such-source")
    (['imgui_draw.cpp'], [])
    """
    recipe = RECIPES / f"{source}.toml"
    if not recipe.is_file():
        return []
    return tomllib.loads(recipe.read_text(encoding="utf-8")).get("source", {}).get("notices", [])


def entries(name: str, source: dict) -> list[str]:
    """`listed`, without the files a build of `source` never sees: a source pinned as single `files` fetches and
    compiles only those, where an archive is the whole tree. Official binaries hold no source: the notices are those of
    the source they are `built-from`, which names its `recipe`."""
    if "built-from" in source:
        return []
    found = listed(source.get("recipe", name))
    if "archive" not in source and "files" in source:
        return [entry for entry in found if entry in source["files"]]
    return found


def states_copyright(line: str) -> bool:
    """Whether a line names the holder of a copyright, rather than only using the word.

    >>> states_copyright("Copyright (c) Ann"), states_copyright("copyright laws")
    (True, False)
    """
    line = line.lower()
    return "copyright" in line and ("(c)" in line or "©" in line or bool(re.search(r"(?<!\d)(19|20)\d\d(?!\d)", line)))


def in_text(text: str, xml: bool) -> list[str]:
    """The notices of one file: its comments that state a copyright, or an XML file's `<copyright>` elements."""
    if xml:
        return [body.strip() for body in re.findall(r"<copyright>(.*?)</copyright>", text, re.DOTALL)]
    comments = (match.group("block") or (match.group("line") or "").rstrip() for match in TOKEN.finditer(text))
    return [comment for comment in comments if any(map(states_copyright, comment.split("\n")))]


def gather(tree: Path, entries: list[str]) -> str:
    """The notices of the files `entries` name in `tree`, each once, under the files that hold it.
    An entry is a file, or `folder/*.ext` for every file of a folder with that ending."""
    notices: dict[str, list[str]] = {}
    for entry in entries:
        folder, star, ending = entry.partition("/*")
        names = [entry]
        if star:
            names = sorted(f"{folder}/{path.name}" for path in (tree / folder).iterdir() if path.name.endswith(ending))
            if not names:
                raise SystemExit(f"{tree / folder}: no file ends in {ending}")
        for name in names:
            text = (tree / name).read_bytes().decode("utf-8", errors="replace")
            for notice in in_text(text, name.endswith(".xml")):
                notices.setdefault(notice, []).append(name)
    return "\n".join(f"{', '.join(held)}\n\n{notice}\n" for notice, held in notices.items())
