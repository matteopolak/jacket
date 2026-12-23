#!/usr/bin/env python3
"""Check that every licence compiled into a library jacket builds is shipped with it.

For each recipe's default version, the pinned source is fetched and every file that can be compiled
into the library is read: the recipe's units and every file they include, under any condition, so
that every system is covered at once; for a CMake build, every source under `src/`.

`--fill` builds the libraries as `jacket dep fill` does and checks the files the compilers really
read, so it holds for this system whatever the recipe's globs say: `cc` and `c++` are wrapped to list
each unit's dependencies, and `cl` is told to write them (`/sourceDependencies`). A release is filled
this way on every platform (tools/ci/package_release.sh).

In both, a comment that
asks a binary's distributor to repeat its notice (MIT, BSD, ISC and the like) must have its
holders named in the recipe's `license` files or in a file its `notices` gather.

    python3 tools/ci/recipe_licences.py [--all-versions]
    python3 tools/ci/recipe_licences.py --fill DIR --jacket target/release/jacket
"""

import argparse
import hashlib
import html
import contextlib
import json
import operator
import os
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bindings import recipe_tests
from toolkit.download import cache_dir, pinned
from toolkit.repo import ROOT

import tomllib

RECIPES = ROOT / "tools/bindings/recipes"
SOURCE_ENDINGS = {".c", ".h", ".m", ".cc", ".cpp", ".hpp", ".inl"}
INCLUDE = re.compile(r'^[ \t]*#[ \t]*(?:include|import)[ \t]*(["<])([^">]+)[">]', re.M)
# Words that ask whoever passes a binary on to repeat the notice. zlib's licence has none of them.
BINARY_CLAUSE = re.compile(
    r"above copyright notice|redistributions in binary form|permission is hereby granted"
    r"|permission to use, copy, modify|spdx-license-identifier:\s*\(?\s*(mit|bsd|apache|isc)"
)
# The same licences by name, which ask as much in a comment that says who holds the copyright.
NAMED_LICENCE = re.compile(r"\b(mit|bsd|apache|isc) licen[sc]e\b")
# A comment that sends its reader to the licence file, whose own text says who holds the copyright.
# A file at an address is not in the source.
LICENCE_FILE = re.compile(r"(\blicen[sc]e\.\w+|\b(file|see) \"?(licen[sc]e|copying))\b(?!\S* in http)")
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
    >>> sorted(holders("Copyright (C) 2019-present, Ann B."))
    ['ann b']
    >>> sorted(holders("// SPDX-FileCopyrightText: 2023 Ann B"))
    ['ann b']
    >>> sorted(holders("Copyright (C) 2016-2026, by Ann B (ann@example.com)"))
    ['ann b']
    """
    found = set()
    for line in text.splitlines():
        low = plain(line)
        if "copyright" not in low or not re.search(r"\(c\)|©|\b(19|20)\d\d\b", low):
            continue
        # SPDX writes `SPDX-FileCopyrightText: <years> <holder>`.
        name = low.split("copyright", 1)[1].removeprefix("text:")
        name = re.sub(r"\(c\)|©|\b(19|20)\d\d(-present)?\b|all rights reserved|<[^>]*>|\([^)]*@[^)]*\)", " ", name)
        name = " ".join(name.split()).strip(" .,;:-").removeprefix("by ")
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
        if PUBLIC_DOMAIN.search(words):
            continue
        if BINARY_CLAUSE.search(words):
            found |= holders(comment) or holders(text)
        elif NAMED_LICENCE.search(words) and not LICENCE_FILE.search(words):
            found |= holders(comment)
    return found


def place(tree: Path, others: dict[str, Path], path: str) -> Path:
    """Where a path of a recipe's is: below its source, below the `[sources]` entry `@<name>/` names, or beside the
    recipe for `@recipe/`."""
    if path.startswith("@"):
        name, _, rest = path[1:].partition("/")
        return others[name] / rest
    return tree / path


def compiled(tree: Path, build: dict, others: dict[str, Path] | None = None) -> list[Path]:
    """Every file of `tree`, and of the other sources, that can be compiled into the library `build` describes. The
    recipe's own files are in the folder `others` holds as `recipe`."""
    others = {"recipe": RECIPES} | (others or {})
    own = others["recipe"]
    if "cmake" in build:
        return sorted(p for p in (tree / "src").rglob("*") if p.suffix in SOURCE_ENDINGS and p.is_file())
    tables = [build, *(value for value in build.values() if isinstance(value, dict))]
    headers = [own / name for table in tables for name in table.get("headers", [])]
    folders = [own] if headers else []
    folders += [place(tree, others, folder) for table in tables for folder in table.get("include", [])]
    pending = headers + [place(tree, others, unit) for table in tables for unit in table.get("units", [])]
    pending += [own / name for table in tables for name in table.get("sources", [])]
    inside = [folder.resolve() for folder in (tree, *others.values())]
    seen: set[Path] = set()
    while pending:
        path = pending.pop().resolve()
        if path in seen or not path.is_file() or not any(path.is_relative_to(folder) for folder in inside):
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
        if star and not (tree / folder).is_dir():
            sys.exit(f"recipe_licences: `notices` names {entry}, and the source has no folder {folder}")
        found += sorted(p for p in (tree / folder).iterdir() if p.name.endswith(ending)) if star else [tree / entry]
    return found


def own_folder(recipe: str) -> Path:
    """Where the files a recipe names are: in its own folder when it has one, else beside it."""
    folder = RECIPES / recipe
    return folder if folder.is_dir() else RECIPES


def shipped_holders(tree: Path, source: dict) -> set[str]:
    """The holders the `license` files and gathered notices of a recipe's `source` name."""
    shipped: set[str] = set()
    for name in source.get("license", []):
        shipped |= holders(read(tree / name))
    for path in matching(tree, source.get("notices", [])):
        text = read(path)
        if path.suffix == ".xml":
            shipped |= holders(html.unescape("\n".join(re.findall(r"<copyright>(.*?)</copyright>", text, re.S))))
        else:
            for comment in comments(text):
                shipped |= holders(comment)
    return shipped


def uncovered(tree: Path, source: dict, build: dict,
              others: dict[str, tuple[Path, dict]] | None = None, own: Path | None = None) -> dict[str, list[str]]:
    """For each compiled file, the holders it asks to be named that the recipe's licences and
    notices do not name. `others` holds the folder and table of each `[sources]` entry, and `own` is the
    folder of the recipe's files (`own_folder`)."""
    tree = tree.resolve()
    others = others or {}
    shipped = shipped_holders(tree, source)
    for folder, table in others.values():
        shipped |= shipped_holders(folder, table)
    trees = {name: folder for name, (folder, _) in others.items()} | {"recipe": own or RECIPES}
    found = {}
    for path in compiled(tree, build, trees):
        missing = required(path) - shipped
        if missing:
            found[relative(path, tree, trees)] = sorted(missing)
    return found


def relative(path: Path, tree: Path, others: dict[str, Path]) -> str:
    """`path` as a recipe writes it."""
    for name, folder in others.items():
        if path.is_relative_to(folder.resolve()):
            return f"@{name}/{path.relative_to(folder.resolve()).as_posix()}"
    return path.relative_to(tree.resolve()).as_posix()


def in_range(version: str, wanted: str) -> bool:
    """Whether `version` is in a `[[when]]` range: comparisons that must all hold. A commit counts as the release
    before its `-`.

    >>> in_range("1.8.3", "<1.9"), in_range("3.5.0", ">=3.2, <3.5"), in_range("13", "=13.3")
    (True, False, False)
    >>> in_range("1.3.1-67a14bf4", ">=1.3.1"), in_range("1.3.1-67a14bf4", "<1.3.1")
    (True, False)
    """
    def numbers(text: str) -> list[int]:
        parts = [int(part) for part in text.split(".")]
        return parts + [0] * (4 - len(parts))

    compare = {"<": operator.lt, "<=": operator.le, "=": operator.eq, ">=": operator.ge, ">": operator.gt}
    version = version.partition("-")[0]
    for part in wanted.split(","):
        mark, limit = re.fullmatch(r"\s*(<=|>=|<|>|=)\s*([\d.]+)\s*", part).groups()
        if not compare[mark](numbers(version), numbers(limit)):
            return False
    return True


def merged(table: dict, changes: dict) -> dict:
    """`table` with the values of `changes`, those of a table inside it one by one."""
    both = {key: merged(table[key], value) for key, value in changes.items()
            if isinstance(value, dict) and isinstance(table.get(key), dict)}
    return table | changes | both


def of_version(table: dict, version: str) -> dict:
    """The recipe `table` with the values of each `[[when]]` that holds `version`."""
    for when in table.get("when", []):
        if in_range(version, when["versions"]):
            table = merged(table, {key: value for key, value in when.items() if key != "versions"})
    return table


def pin(table: dict, version: str) -> dict:
    """The `[versions]` entry of `version`, a hash written as a table."""
    entry = table["versions"][version]
    return {"sha256": entry} if isinstance(entry, str) else entry


def source_hash(entry: dict) -> str:
    """The hash jacket names a pinned source by: its archive's, or that of the list of its `files`."""
    files = entry.get("files")
    if not files:
        return entry["sha256"]
    return hashlib.sha256("".join(f"{files[path]}  {path}\n" for path in sorted(files)).encode()).hexdigest()


def source_folder(entry: dict) -> str:
    """The name of the folder jacket's cache has a pinned source in: the start of its hash
    (`short` in crates/jacket/src/recipe/fetch.rs)."""
    return source_hash(entry)[:24]


def fetched(recipe: str, version: str, url: str, sha256: str) -> Path:
    """The pinned file at `url`, downloaded once."""
    try:
        return pinned(url, sha256, f"pinned/{sha256}")
    except OSError as error:
        raise SystemExit(f"could not fetch the source of {recipe} {version} from {url}\n{error}") from error


def unpacked(recipe: str, version: str, url: str, entry: dict, root: str) -> Path:
    """The folder `root` of the pinned archive at `url`, downloaded and unpacked once, or the folder of the `files`."""
    sha256 = source_hash(entry)
    folder = cache_dir() / "recipe-sources" / recipe / sha256
    if "files" in entry:
        for path, digest in entry["files"].items():
            target = folder / path
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(fetched(recipe, version, url.replace("{file}", path), digest), target)
        return folder
    if not (folder / root).is_dir():
        archive = fetched(recipe, version, url, sha256)
        partial = folder.with_name(sha256 + ".part")
        with tarfile.open(archive) as tar:
            tar.extractall(partial, filter="data")
        partial.rename(folder)
    return folder / root


def source_tree(recipe: str, table: dict, version: str) -> Path:
    """The pinned source of `version`."""
    source, own = table["source"], pin(table, version)
    written = version.replace(".", source.get("separator", "."))
    tag = source.get("tag", "").format(version=written)
    url, root = (own.get(key, source.get(key, "")).replace("{tag}", tag).replace("{numbers}", written)
                 .replace("{version}", version) for key in ("url", "root"))
    return unpacked(recipe, version, url, own, root)


def other_trees(recipe: str, table: dict) -> dict[str, tuple[Path, dict]]:
    """The folder and table of each `[sources]` entry, and of each recipe in `[dependencies]`, at the version jacket
    ships: its module ships the notices of what a build reads of it."""
    found = {}
    for name in table.get("dependencies", {}):
        needed = tomllib.loads((RECIPES / f"{name}.toml").read_text(encoding="utf-8"))
        needed = of_version(needed, needed["default"])
        found |= other_trees(name, needed)
        found[name] = (source_tree(name, needed, needed["default"]), needed["source"])
    for name, other in table.get("sources", {}).items():
        url, root = (other.get(key, "").replace("{version}", other["version"]) for key in ("url", "root"))
        found[name] = (unpacked(recipe, other["version"], url, other, root), other)
    return found


def check(recipe: str, version: str | None = None) -> dict[str, list[str]]:
    """What `uncovered` finds in a pinned version of `recipe`. A recipe for a system library compiles nothing."""
    table = tomllib.loads((RECIPES / f"{recipe}.toml").read_text(encoding="utf-8"))
    version = version or table["default"]
    table = of_version(table, version)
    tree = source_tree(recipe, table, version)
    return uncovered(tree, table["source"], table.get("build", {}), other_trees(recipe, table), own_folder(recipe))


def names() -> list[str]:
    return sorted(path.stem for path in RECIPES.glob("*.toml"))


def dependencies(rule: str) -> list[str]:
    r"""The files of a make rule, as a compiler writes its dependencies.

    >>> dependencies("a.o: a.c \\\n /x/b\\ c.h /x/d.h\n")
    ['a.c', '/x/b c.h', '/x/d.h']
    """
    _, _, files = rule.replace("\\\n", " ").partition(": ")
    return [name.replace("\\ ", " ") for name in re.split(r"(?<!\\)\s+", files.strip()) if name]


def note(log: Path, files: list[str]) -> None:
    """Records, for each file a unit read, who it asks to be named: at once, as a build deletes the
    headers it generated."""
    with open(log / f"{os.getpid()}.jsonl", "a", encoding="utf-8") as out:
        for name in files:
            path = Path(name).resolve()
            if path.is_file():
                out.write(json.dumps([path.as_posix(), sorted(required(path))]) + "\n")


def wrapped(compiler: str, log: str, arguments: list[str]) -> int:
    """Runs `compiler`, and after a unit that compiled, notes what it read: from the dependency file the
    compile writes itself, or one it is asked for. Compiling once matters: a precompiled header's flags
    make a second, listing run emit the header."""
    if "-c" not in arguments:
        return subprocess.call([compiler, *arguments])
    with tempfile.TemporaryDirectory() as folder:
        if "-MF" in arguments:
            listed, extra = Path(arguments[arguments.index("-MF") + 1]), []
        else:
            listed = Path(folder) / "read.d"
            extra = ["-MD", "-MF", str(listed)]
        code = subprocess.call([compiler, *arguments, *extra])
        if code == 0:
            note(Path(log), dependencies(listed.read_text(encoding="utf-8", errors="replace")))
    return code


def cl_reports(folder: Path, recipe: str) -> dict[str, str]:
    """The environment in which `cl` lists below `folder` what each unit of `recipe` reads. It names a list after
    the source file alone, so each recipe has its own folder: several have a `xxhash.c`. A library another one
    needs is listed with the one that builds it."""
    own = folder / recipe
    own.mkdir(parents=True, exist_ok=True)
    # `cl` reads options from `CL`.
    return {"CL": f'/sourceDependencies "{own}\\\\"'}


def wrappers(folder: Path, log: Path) -> dict[str, str]:
    """The environment in which every compile of a build notes what it read into `log`; on Windows, see
    [`cl_reports`], which gives it for one recipe."""
    folder.mkdir(exist_ok=True)
    if os.name == "nt":
        return {}
    for name in ("cc", "c++"):
        real = shutil.which(name)
        if real is None:
            raise SystemExit(f"`{name}` is not on PATH")
        script = folder / name
        script.write_text(f"#!{sys.executable}\nimport sys\nsys.path.insert(0, {str(Path(__file__).parent)!r})\n"
                          f"import recipe_licences\nsys.exit(recipe_licences.wrapped({real!r}, {str(log)!r}, sys.argv[1:]))\n",
                          encoding="utf-8")
        script.chmod(0o755)
    return {"PATH": f"{folder}{os.pathsep}{os.environ['PATH']}", "CC": str(folder / "cc"), "CXX": str(folder / "c++")}


def read_log(log: Path, listed: Path) -> dict[str, set[str]]:
    """What the units of a build read, and who each file asks to be named."""
    found: dict[str, set[str]] = {}
    for path in log.glob("*.jsonl"):
        for line in path.read_text(encoding="utf-8").splitlines():
            name, names_ = json.loads(line)
            found.setdefault(name, set()).update(names_)
    for path in listed.rglob("*.json"):
        data = json.loads(path.read_text(encoding="utf-8-sig"))["Data"]
        for name in [data["Source"], *data["Includes"]]:
            file = Path(name)
            if file.is_file():
                # `cl` writes these paths in lower case.
                real = file.resolve()
                found.setdefault(real.as_posix(), set()).update(required(real))
    return found


def unshipped_of_build(read_files: dict[str, set[str]], sources: Path) -> dict[str, list[str]]:
    """The files of a fill that ask for a notice their recipe does not ship. `sources` is the cache's
    folder of fetched sources. A recipe that is built and none of whose files was read is an error: the check
    saw nothing. One without `[build]` binds a library of the system and has nothing to compile, and neither has one whose
    project publishes it built. One that this system does not build is named."""
    failures: dict[str, list[str]] = {}
    for recipe in names():
        table = tomllib.loads((RECIPES / f"{recipe}.toml").read_text(encoding="utf-8"))
        if recipe_tests.HOST not in table.get("systems", recipe_tests.SYSTEMS) and "build" in table:
            print(f"{recipe}: does not build for {recipe_tests.HOST}")
            continue
        version = table["default"]
        if "prebuilt" in table.get("build", {}):
            print(f"{recipe} {version}: its project publishes it built")
            continue
        folder = sources / recipe / version
        tree = folder / source_folder(pin(table, version))
        # The recipe's own source and each of its `[sources]`.
        inside = folder.resolve().as_posix().lower() + "/"
        # What the build itself generates from the source, in its work folder.
        generated = f"/jacket-{recipe}-{version}-".lower()
        mine = {name: who for name, who in read_files.items()
                if name.lower().startswith(inside) or generated in name.lower()}
        if "build" in table and not any(name.lower().startswith(inside) for name in mine):
            raise SystemExit(f"{recipe} {version}: no compile of its source was seen, so nothing was checked")
        shipped = shipped_holders(tree, table["source"])
        for other in table.get("sources", {}).values():
            shipped |= shipped_holders(folder / source_folder(other), other)
        print(f"{recipe} {version}: {len(mine)} files compiled")
        for name, who in sorted(mine.items()):
            if who - shipped:
                failures[f"{recipe} {version}: {name}"] = sorted(who - shipped)
    return failures


@contextlib.contextmanager
def with_environment(environment: dict[str, str]):
    """Runs with `environment` as this process's, which what it starts inherits."""
    kept = dict(os.environ)
    os.environ.update(environment)
    try:
        yield
    finally:
        os.environ.clear()
        os.environ.update(kept)


def fill(jacket: Path, out: Path) -> int:
    """Builds every recipe's default version into `out` from an empty cache, then checks what was read."""
    with tempfile.TemporaryDirectory(prefix="recipe-licences-") as folder:
        work = Path(folder).resolve()
        log, cache = work / "log", work / "cache"
        log.mkdir()
        listed = work / "compilers"
        environment = dict(os.environ, **wrappers(listed, log), XDG_CACHE_HOME=str(cache), LOCALAPPDATA=str(cache))
        own = (lambda name: cl_reports(listed, name)) if os.name == "nt" else (lambda name: {})
        with with_environment(environment):
            recipe_tests.fill(jacket, out, own=own)
        sources = next(cache.rglob("recipes/sources"), None)
        if sources is None:
            raise SystemExit(f"the fill kept no sources below {cache}")
        failures = unshipped_of_build(read_log(log, listed), sources)
    for name, who in failures.items():
        print(f"error: {name} is compiled into the library, and no shipped licence or notice names: {'; '.join(who)}")
    return int(bool(failures))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--all-versions", action="store_true", help="every pinned version, not only the default")
    parser.add_argument("--fill", metavar="DIR", type=Path, help="build every default version into DIR and check it")
    parser.add_argument("--jacket", type=Path, help="the jacket that builds, with --fill")
    args = parser.parse_args()
    if args.fill:
        if not args.jacket:
            parser.error("--fill needs --jacket")
        return fill(args.jacket.resolve(), args.fill)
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
