"""Find the sources a tool compiles with its own flags: `stdlib/**/tests/driven/`.

A module's `tests/` directory holds the programs `stdlib_runtime.py` runs as they are. What
a checker builds with special flags, inputs or native cross-checks (code generators' headers and
expected outputs, debugger and profiler fixtures, process helpers) lives in `tests/driven/`
beside them and is never discovered as a case. File names in these directories are unique
across the stdlib, so a tool names the file and not the module that owns it.
"""

import re
from functools import lru_cache
from toolkit.repo import ROOT

MAIN = re.compile(r"^main\s*::", re.M)
GENERATED_MODULE = re.compile(r'#import\s+"([\w-]+-generated)"')



@lru_cache(maxsize=1)
def _index():
    index = {}
    for directory in sorted((ROOT / "stdlib").glob("**/tests/driven")):
        for path in sorted(p for p in directory.rglob("*") if p.is_file()):
            relative = path.relative_to(directory).as_posix()
            if relative in index:
                raise RuntimeError(f"driven file name is not unique: {relative}")
            index[relative] = path
    return index


def driven(name):
    """The path of the driven source `name`, relative to its `tests/driven` directory."""
    try:
        return _index()[name]
    except KeyError:
        raise FileNotFoundError(f"no stdlib/**/tests/driven/{name}") from None


def driven_matching(pattern):
    """Every driven file directly in a `tests/driven` directory whose name matches the glob
    `pattern`, in a stable order. Files in sub-directories are named in full by `driven`."""
    from fnmatch import fnmatch

    return [
        path
        for name, path in sorted(_index().items())
        if "/" not in name and fnmatch(name, pattern)
    ]


def entry_points():
    """Every driven program with a top-level `main`, by its name relative to its `tests/driven` directory."""
    return {
        name: path
        for name, path in sorted(_index().items())
        if name.endswith(".jai") and MAIN.search(path.read_text(encoding="utf-8"))
    }


def named_by_tools(*, excluding=()):
    """The driven programs something else names: their file name or stem, quoted or at the end of a path, in a
    Python file under `tools/` other than those called `excluding`, or in another driven source (a program that
    is loaded, built or read by a neighbour is that neighbour's input, not a program of its own). A tool that
    builds a name from parts lists the parts as whole names somewhere, so those programs are found too."""
    text = "".join(
        path.read_text(errors="ignore", encoding="utf-8")
        for path in sorted((ROOT / "tools").rglob("*.py"))
        if path.name not in excluding
    )
    entries = entry_points()
    neighbours = {
        name: path.read_text(errors="ignore", encoding="utf-8")
        for name, path in _index().items()
        if path.suffix in {".jai", ".h", ".hpp", ".c", ".cpp", ".m", ".inc"}
    }
    named = set()

    for name in entries:
        stem = re.escape(name.removesuffix(".jai").rsplit("/", 1)[-1])
        pattern = re.compile(rf"""(?<=["'/%]){stem}(?:\.jai|["'])""")

        if pattern.search(text) or any(pattern.search(body) for other, body in neighbours.items() if other != name):
            named.add(name)

    return named
