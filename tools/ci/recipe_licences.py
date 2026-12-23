#!/usr/bin/env python3
"""Check that every licence compiled into a library jacket builds is shipped with it.

For each recipe's default version, the pinned source is fetched and every file that can be compiled
into the library is read: the recipe's units and every file they include, under any condition, so
that every system is covered at once; for a CMake build, every source under `src/`. A comment that
asks a binary's distributor to repeat its notice (MIT, BSD, ISC and the like) must have its
holders named in the recipe's `license` files or in a file its `notices` gather.

    python3 tools/ci/recipe_licences.py [--all-versions]
"""

import argparse
import re
import sys
import tarfile
import tomllib
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.download import cache_dir, pinned
from toolkit.repo import ROOT

RECIPES = ROOT / "tools/bindings/recipes"
SOURCE_ENDINGS = {".c", ".h", ".m", ".cc", ".cpp", ".hpp", ".inl"}
INCLUDE = re.compile(r'^[ \t]*#[ \t]*(?:include|import)[ \t]*(["<])([^">]+)[">]', re.M)
# Words that ask whoever passes a binary on to repeat the notice. zlib's licence has none of them.
BINARY_CLAUSE = re.compile(
    r"above copyright notice|redistributions in binary form|permission is hereby granted"
    r"|permission to use, copy, modify|spdx-license-identifier:\s*\(?\s*(mit|bsd|apache|isc)"
)
# A choice that includes the public domain asks for nothing: stb and miniaudio word it so.
PUBLIC_DOMAIN = re.compile(r"(choose whichever|choice of).*public domain|public domain.*(choose whichever|choice of)")
COMMENT = re.compile(
    r'"(?:\\.|[^"\\\n])*"|\'(?:\\.|[^\'\\\n])*\'|(/\*.*?\*/|(?:^[ \t]*//[^\n]*\n?)+|//[^\n]*)', re.S | re.M
)


def comments(text: str) -> list[str]:
    """The comments of C source, a run of `//` lines as one.

    >>> comments('char *a = "/* no */";\\n// one\\n// two\\nint b; /* three */\\n')
    ['// one\\n// two\\n', '/* three */']
    """
    return [found.group(1) for found in COMMENT.finditer(text) if found.group(1)]


def plain(line: str) -> str:
    """A line without its comment marks, spacing and case."""
    return " ".join(re.sub(r"^[\s/*#;>-]+|[\s*/]+$", "", line).split()).lower()


def holders(text: str) -> set[str]:
    """Who the lines of `text` name as holding a copyright, without the years.

    >>> sorted(holders(" * Copyright (c) 2011-2020, Ann B.\\n to avoid copyright issues\\n"))
    ['ann b']
    >>> sorted(holders("Copyright (c) Ann B. All rights reserved."))
    ['ann b']
    """
    found = set()
    for line in text.splitlines():
        low = plain(line)
        if "copyright" not in low or not re.search(r"\(c\)|©|\b(19|20)\d\d\b", low):
            continue
        name = low.split("copyright", 1)[1]
        name = re.sub(r"\(c\)|©|\b(19|20)\d\d\b|all rights reserved|<[^>]*>", " ", name)
        name = " ".join(name.split()).strip(" .,;:-")
        if name:
            found.add(name)
    return found


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8", errors="replace")


def required(path: Path) -> set[str]:
    """The holders a binary made from `path` has to name."""
    text = read(path)
    found = set()
    for comment in comments(text):
        words = " ".join(plain(line) for line in comment.splitlines())
        if BINARY_CLAUSE.search(words) and not PUBLIC_DOMAIN.search(words):
            found |= holders(comment) or holders(text)
    return found


def compiled(tree: Path, build: dict) -> list[Path]:
    """Every file of `tree` that can be compiled into the library `build` describes."""
    if "cmake" in build:
        return sorted(p for p in (tree / "src").rglob("*") if p.suffix in SOURCE_ENDINGS and p.is_file())
    tables = [build, *(value for value in build.values() if isinstance(value, dict))]
    folders = [tree / folder for table in tables for folder in table.get("include", [])]
    pending = [tree / unit for table in tables for unit in table.get("units", [])]
    seen: set[Path] = set()
    while pending:
        path = pending.pop().resolve()
        if path in seen or not path.is_file() or not path.is_relative_to(tree.resolve()):
            continue
        seen.add(path)
        for mark, name in INCLUDE.findall(read(path)):
            beside = [path.parent] if mark == '"' else []
            found = next((folder / name for folder in beside + folders if (folder / name).is_file()), None)
            if found:
                pending.append(found)
    return sorted(seen)


def matching(tree: Path, entries: list[str]) -> list[Path]:
    """The files the `notices` entries name, as jacket reads them: a file, or `folder/*.ext`."""
    found = []
    for entry in entries:
        folder, star, ending = entry.partition("/*")
        found += sorted(p for p in (tree / folder).iterdir() if p.name.endswith(ending)) if star else [tree / entry]
    return found


def uncovered(tree: Path, source: dict, build: dict) -> dict[str, list[str]]:
    """For each compiled file, the holders it asks to be named that the recipe's licences and
    notices do not name."""
    shipped: set[str] = set()
    for name in source.get("license", []):
        shipped |= holders(read(tree / name))
    for path in matching(tree, source.get("notices", [])):
        text = read(path)
        if path.suffix == ".xml":
            shipped |= holders("\n".join(re.findall(r"<copyright>(.*?)</copyright>", text, re.S)))
        else:
            for comment in comments(text):
                shipped |= holders(comment)
    found = {}
    for path in compiled(tree, build):
        missing = required(path) - shipped
        if missing:
            found[path.relative_to(tree.resolve()).as_posix()] = sorted(missing)
    return found


def source_tree(recipe: str, table: dict, version: str) -> Path:
    """The pinned source of `version`, downloaded and unpacked once."""
    source = table["source"]
    sha256 = table["versions"][version]
    written = version.replace(".", source.get("separator", "."))
    tag = source["tag"].format(version=written)
    root = source["root"].format(version=written, tag=tag)
    folder = cache_dir() / "recipe-sources" / recipe / sha256
    if not (folder / root).is_dir():
        archive = pinned(source["url"].format(version=written, tag=tag), sha256, f"pinned/{sha256}")
        partial = folder.with_name(sha256 + ".part")
        with tarfile.open(archive) as tar:
            tar.extractall(partial, filter="data")
        partial.rename(folder)
    return folder / root


def check(recipe: str, version: str | None = None) -> dict[str, list[str]]:
    table = tomllib.loads((RECIPES / f"{recipe}.toml").read_text(encoding="utf-8"))
    version = version or table["default"]
    tree = source_tree(recipe, table, version)
    return uncovered(tree, table["source"], table["build"])


def names() -> list[str]:
    return sorted(path.stem for path in RECIPES.glob("*.toml"))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--all-versions", action="store_true", help="every pinned version, not only the default")
    args = parser.parse_args()
    failed = 0
    for recipe in names():
        table = tomllib.loads((RECIPES / f"{recipe}.toml").read_text(encoding="utf-8"))
        for version in (table["versions"] if args.all_versions else [table["default"]]):
            missing = check(recipe, version)
            print(f"{recipe} {version}: {len(missing)} files with a notice that is not shipped")
            for path, lines in missing.items():
                print(f"  {path}: {'; '.join(lines)}")
            failed += bool(missing)
    return int(failed > 0)


if __name__ == "__main__":
    sys.exit(main())
