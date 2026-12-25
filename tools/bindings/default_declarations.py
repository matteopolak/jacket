#!/usr/bin/env python3
"""Write the declarations in `bindings/any` from the recipes' default versions, or check that they are up to date.

A module of the standard library that wraps a library imports `Extensions/Bindings/<Name>`. A release holds that module
built for its platform; a checkout and a compile for another platform read the text here (docs/tools/recipes.md). The
text is what the recipe gives, except for the library it names when jacket builds it: the one the release keeps in
`native-libs/<platform>`. A library of the system keeps its name, and one fill reads its headers for every system: where
their texts differ, each is `declarations/<os>.jai` and `module.jai` loads that of the target. A system whose C compiler gives other types (an enum is `s32` with Microsoft's) has files of its own,
`declarations/<os>.jai`, which only that system writes and checks; the others share `declarations.jai`.

    python3 tools/bindings/default_declarations.py            # write all of them
    python3 tools/bindings/default_declarations.py xxhash     # that of one recipe
    python3 tools/bindings/default_declarations.py --check    # fail when a file differs, and show how

It builds each recipe with `jacket dep fill`, so it needs what tools/bindings/recipe_tests.py needs.

Exit status: 0 written or up to date, 1 a file differs.
"""

import argparse
import difflib
import re
import sys
import tempfile
from pathlib import Path
from typing import NamedTuple

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bindings import recipe_tests
from toolkit.repo import ROOT, cargo_binary
from toolkit.upstream import Manifest
import tomllib

DEFAULTS = Path("bindings/any/Extensions/Bindings")


class Default(NamedTuple):
    library: str | None  # the library of tools/bindings/sources.json that the text's library is; None: the system's
    own: tuple[str, ...] = ()  # the systems with files of their own


# The recipes with a text in the repository.
LIBRARIES = {"gl": Default(None), "xxhash": Default("xxhash070", ("windows",))}
BUILT = {".a", ".dll", ".dylib", ".lib", ".pdb", ".so"}
LOAD = re.compile(r'^#load "([^"]+\.jai)";$', re.M)
LIBRARY = re.compile(r'^(\w+ :: #library) "[^"]*";$', re.M)


def of_native_libs(text: str, library: str) -> str:
    """The declarations `text` with their library taken from `native-libs/<platform>`.

    >>> of_native_libs('libz :: #library "libz";\\nf :: () #foreign libz;\\n', "zlib13")
    'libz :: #library,system "zlib13";\\nf :: () #foreign libz;\\n'
    """
    found, count = LIBRARY.subn(rf'\1,system "{library}";', text)
    if count != 1:
        raise ValueError(f"the declarations name {count} libraries, not one")
    return found


def of_system(texts: dict[str, str], system: str, own: tuple[str, ...]) -> dict[str, str]:
    """The files `texts` that `system` built, where each system of `own` has its own of all but `module.jai`.

    >>> built = {"module.jai": '#load "declarations.jai";\\n', "declarations.jai": "X :: 1;\\n", "LICENSE": "terms\\n"}
    >>> list(of_system(built, "linux", ("windows",)))
    ['module.jai', 'declarations.jai', 'LICENSE']
    >>> list(of_system(built, "windows", ("windows",)))
    ['module.jai', 'declarations/windows.jai', 'LICENSE']
    >>> print(of_system(built, "linux", ("windows",))["module.jai"], end="")
    #if OS == .WINDOWS {
        #load "declarations/windows.jai";
    } else {
        #load "declarations.jai";
    }
    """
    def path(name: str, of: str) -> str:
        return f"{name.removesuffix('.jai')}/{of}.jai" if of in own else name

    def choice(load: re.Match) -> str:
        branches = [f'#if OS == .{of.upper()} {{\n    #load "{path(load[1], of)}";\n}}' for of in own]
        return " else ".join([*branches, f'{{\n    {load[0]}\n}}'])

    found = {}
    for name, text in texts.items():
        if name == "module.jai" and own:
            text = LOAD.sub(choice, text)
        found[path(name, system) if name.endswith(".jai") and name != "module.jai" else name] = text
    return found


def written(module: Path, library: str | None) -> dict[str, str]:
    """The files of the text for the built module in the folder `module`, by name: all but its libraries."""
    texts = {path.relative_to(module).as_posix(): path.read_text(encoding="utf-8")
             for path in sorted(module.rglob("*")) if path.is_file() and path.suffix not in BUILT}
    if library is None:
        return texts
    return {name: of_native_libs(text, library) if name == "declarations.jai" else text for name, text in texts.items()}


def loader(header: str, systems: list[str]) -> str:
    """The `module.jai` that loads the declarations of the target's system; the last one serves any other system.

    >>> print(loader("// H", ["linux", "macos"]), end="")
    // H
    <BLANKLINE>
    #if OS == .LINUX {
        #load "declarations/linux.jai";
    } else {
        #load "declarations/macos.jai";
    }
    """
    *tested, last = systems
    chain = "".join(f'#if OS == .{system.upper()} {{\n    #load "declarations/{system}.jai";\n}} else '
                    for system in tested)
    return f'{header}\n\n{chain}{{\n    #load "declarations/{last}.jai";\n}}\n'


def of_systems(texts: dict[str, dict[str, str]]) -> dict[str, str]:
    """One folder of text from that of each system.

    >>> sorted(of_systems({"linux": {"module.jai": "// H\\n", "declarations.jai": "a"},
    ...                    "windows": {"module.jai": "// H\\n", "declarations.jai": "b"}}))
    ['declarations/linux.jai', 'declarations/windows.jai', 'module.jai']
    """
    first = next(iter(texts.values()))
    if all(text == first for text in texts.values()):
        return first
    rest = [{name: text for name, text in files.items() if name != "declarations.jai"} for files in texts.values()]
    if any(files != rest[0] for files in rest):
        raise ValueError("the files beside the declarations are not the same for every platform")
    # macOS is last, so its text serves the other Apple systems.
    systems = sorted(texts, key=["windows", "linux", "macos"].index)
    found = rest[0] | {f"declarations/{system}.jai": texts[system]["declarations.jai"] for system in systems}
    found["module.jai"] = loader(first["module.jai"].splitlines()[0], systems)
    return found


def module_of(recipe: str) -> str:
    return tomllib.loads((recipe_tests.RECIPES / f"{recipe}.toml").read_text(encoding="utf-8"))["module"]


def default_version(recipe: str) -> str:
    return tomllib.loads((recipe_tests.RECIPES / f"{recipe}.toml").read_text(encoding="utf-8"))["default"]


def pinned_revision(library: str) -> str:
    """The revision of the source that `native-libs` builds `library` from."""
    manifest = Manifest()
    return manifest.pin(manifest.libraries()[library]["source"])["revision"]


def made(recipe: str, filled: Path) -> dict[str, str]:
    """The files of the text of `recipe` from the folder `filled`, which holds its builds by platform."""
    module, library = module_of(recipe), LIBRARIES[recipe].library
    texts: dict[str, dict[str, str]] = {}
    for folder in recipe_tests.built_modules(filled):
        if folder.name != module:
            continue
        # A library of the system is read for each system; one jacket builds reads the same everywhere it is filled.
        system = folder.relative_to(filled).parts[0].split("-")[0] if library is None else ""
        text = written(folder, library)
        if texts.setdefault(system, text) != text:
            raise ValueError(f"the declarations of {module} are not the same for every platform")
    if not texts:
        raise ValueError(f"{filled} has no {module}")
    return of_systems(texts)


def others(name: str, system: str, own: tuple[str, ...]) -> bool:
    """Whether only a system other than `system` can write the file `name`.

    >>> [others(name, "linux", ("windows",)) for name in ("module.jai", "declarations.jai", "declarations/windows.jai")]
    [False, False, True]
    >>> [others(name, "windows", ("windows",)) for name in ("module.jai", "declarations.jai", "declarations/windows.jai")]
    [False, True, False]
    """
    if not name.endswith(".jai") or name == "module.jai":
        return False
    of = Path(name).stem
    return of != system if of in own else system in own


def held(folder: Path, system: str, own: tuple[str, ...]) -> dict[str, str]:
    """The files below `folder` that `system` can write, by name."""
    names = {path.relative_to(folder).as_posix(): path for path in sorted(folder.rglob("*")) if path.is_file()}
    return {name: path.read_text(encoding="utf-8") for name, path in names.items() if not others(name, system, own)}


def differences(folder: str, have: dict[str, str], want: dict[str, str]) -> list[str]:
    """How the files `have` of `folder` differ from the files `want`, as the lines of a diff.

    >>> differences("bindings/any/A", {"a.jai": "X :: 1;\\n"}, {"a.jai": "X :: 2;\\n"})[2:]
    ['@@ -1 +1 @@', '-X :: 1;', '+X :: 2;']
    >>> differences("bindings/any/A", {"a.jai": "X :: 1;\\n"}, {"a.jai": "X :: 1;\\n"})
    []
    """
    return [line for name in sorted(have.keys() | want.keys())
            for line in difflib.unified_diff(have.get(name, "").splitlines(), want.get(name, "").splitlines(),
                                             f"{folder}/{name}", f"{folder}/{name} (from the recipe)", lineterm="")]


def write(folder: Path, texts: dict[str, str], stale: set[str]) -> None:
    """Writes the files `texts` of `folder`, and removes its files `stale`."""
    for name in stale:
        (folder / name).unlink()
    for name, text in texts.items():
        path = folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8", newline="\n")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("recipe", nargs="*", choices=[[], *LIBRARIES], help="the recipes (default: all)")
    parser.add_argument("--check", action="store_true", help="write nothing, and fail when a file differs")
    parser.add_argument("--jacket", type=Path, help="the jacket to build with; jaic is taken from beside it")
    args = parser.parse_args()
    different = []
    system = {"darwin": "macos", "win32": "windows"}.get(sys.platform, "linux")
    with tempfile.TemporaryDirectory(prefix="default-declarations-") as work:
        for recipe in args.recipe or LIBRARIES:
            recipe_tests.fill((args.jacket or cargo_binary("jacket")).resolve(), Path(work), recipe)
            folder, own = DEFAULTS / module_of(recipe), LIBRARIES[recipe].own
            texts = of_system(made(recipe, Path(work)), system, own)
            have = held(ROOT / folder, system, own)
            different += differences(folder.as_posix(), have, texts)
            if not args.check:
                write(ROOT / folder, texts, have.keys() - texts.keys())
    if different and args.check:
        print("\n".join(different))
        print("\nWrite them with `python3 tools/bindings/default_declarations.py`.", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
