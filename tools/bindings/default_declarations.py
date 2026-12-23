#!/usr/bin/env python3
"""Write the declarations in `bindings/any` from the recipes' default versions, or check that they are up to date.

A module of the standard library that wraps a library imports `Extensions/Bindings/<Name>`. A release holds that module
built for its platform; a checkout and a compile for another platform read the text here (docs/tools/recipes.md). The
text is what the recipe gives, except for the library it names when jacket builds it: the one the release keeps in
`native-libs/<platform>`. A library of the system keeps its name, and one fill reads its headers for every system: where
their texts differ, each is `declarations/<os>.jai` and `module.jai` loads that of the target. The other files of a module, such as a procedure
table, are split the same way.

A record's layout follows the CPU, so the headers are also read for the 32-bit Linux CPUs, s390x and ppc64
(`jacket dep fill --declarations`, against the pinned C library headers), and what differs is written once in
`#if CPU` and `#if ARCHITECTURE` blocks. A row with `wasm` reads both memory widths too, into `declarations/wasm.jai`.

A system whose C compiler gives other types (an enum is `s32` with Microsoft's) has files of its own,
`declarations/<os>.jai`, which only that system writes and checks; the others share `declarations.jai`.

    python3 tools/bindings/default_declarations.py            # write all of them
    python3 tools/bindings/default_declarations.py xxhash     # that of one recipe
    python3 tools/bindings/default_declarations.py --check    # fail when a file differs, and show how

It builds each recipe with `jacket dep fill`, so it needs what tools/bindings/recipe_tests.py needs.

Exit status: 0 written or up to date, 1 a file differs.
"""

import argparse
import difflib
import posixpath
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

sys.path.insert(1, str(ROOT / "tools/bindings/generator"))
import generate  # the CPUs, their C library headers and how `#if` names them
import merge_systems

DEFAULTS = Path("bindings/any/Extensions/Bindings")


class Default(NamedTuple):
    library: str | None  # the library of tools/bindings/sources.json that the text's library is; None: the system's
    own: tuple[str, ...] = ()  # the systems with files of their own
    wasm: bool = False  # the library has a WebAssembly build, whose layouts are in declarations/wasm.jai
    # The recipe builds the library, and the text links the system's copy of it instead: the headers alone are read,
    # and the helpers that link a built copy are left out.
    linked: bool = False


# The recipes with a text in the repository.
LIBRARIES = {
    "curl": Default(None),
    "x11": Default(None),
    "vulkan": Default(None),
    "gl": Default(None),
    "sdl2": Default("SDL2", ("windows", "macos"), linked=True),
    "mimalloc": Default("mimalloc"),
    "harfbuzz": Default("harfbuzz", ("windows",), True),
    "imgui": Default("imgui", ("windows",), linked=True),
    "freetype": Default("freetype", ("windows",), True),
    "meshoptimizer": Default("meshoptimizer", ("windows",), True),
    "mojoshader": Default("mojoshader", ("windows",), True),
    "lz4": Default("lz4", wasm=True),
    "pl_mpeg": Default("pl_mpeg", wasm=True),
    "stb_image": Default("stb_image", ("windows",), True),
    "stb_vorbis": Default("stb_vorbis", ("windows",), True),
    "stb_image_resize": Default("stb_image_resize", ("windows",)),
    "stb_image_write": Default("stb_image_write"),
    "xxhash": Default("xxhash070", ("windows",)),
}
BUILT = {".a", ".dll", ".dylib", ".lib", ".pdb", ".so"}
# What the recipe compiled into them, which jacket leaves beside them.
COMPILED = {".c", ".cmake", ".cpp", ".h"}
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


def is_module(name: str) -> bool:
    """Whether the file `name` is a `module.jai`, which only loads the others."""
    return Path(name).name == "module.jai"


def target(module: str, load: str) -> str:
    """The name of the file that the `module.jai` named `module` loads as `load`.

    >>> target("Core/module.jai", "../declarations.jai"), target("module.jai", "declarations.jai")
    ('declarations.jai', 'declarations.jai')
    """
    return posixpath.normpath(posixpath.join(posixpath.dirname(module), load))


def chosen(load: str, branches: list[tuple[str, str]], other: str) -> str:
    """A choice by `OS`: the file of each system of `branches`, and `other` for the rest.

    >>> print(chosen("../a.jai", [("linux", "a/linux.jai")], "a/macos.jai"))
    #if OS == .LINUX || OS == .ANDROID {
        #load "../a/linux.jai";
    } else {
        #load "../a/macos.jai";
    }
    """
    up = load[:len(load) - len(load.lstrip("./"))]
    # Android has Linux's C library types, so it reads Linux's text.
    tests = {"linux": "OS == .LINUX || OS == .ANDROID"}
    chain = [f'#if {tests.get(system, "OS == ." + system.upper())} {{\n    #load "{up}{file}";\n}}'
             for system, file in branches]
    return " else ".join([*chain, f'{{\n    #load "{up}{other}";\n}}'])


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
    wasm = "declarations/wasm.jai"

    def path(name: str, of: str) -> str:
        return f"{name.removesuffix('.jai')}/{of}.jai" if of in own else name

    def choice(module: str, load: re.Match) -> str:
        loaded = target(module, load[1])
        if loaded not in texts or (not own and loaded != "declarations.jai"):
            return load[0]
        branches = [(of, path(loaded, of)) for of in own]
        if wasm in texts and loaded == "declarations.jai":
            branches.insert(0, ("wasm", wasm))
        return chosen(load[1], branches, loaded) if branches else load[0]

    found = {}
    for name, text in texts.items():
        if is_module(name) and (own or wasm in texts):
            text = LOAD.sub(lambda load: choice(name, load), text)
        apart = name.endswith(".jai") and not is_module(name) and not name.startswith("declarations/")
        found[path(name, system) if apart else name] = text
    return found


def written(module: Path, library: str | None) -> dict[str, str]:
    """The files of the text for the built module in the folder `module`, by name: all but its libraries and their sources."""
    texts = {path.relative_to(module).as_posix(): path.read_text(encoding="utf-8")
             for path in sorted(module.rglob("*")) if path.is_file() and path.suffix not in BUILT | COMPILED}
    if library is None:
        return texts
    # A procedure table's file names the library too.
    return {name: of_native_libs(text, library) if name == "declarations.jai" or LIBRARY.search(text) else text
            for name, text in texts.items()}


# The Linux CPUs a release has no build for, read for their layouts.
CPUS = ("x86", "arm", "powerpc64", "s390x")
WASM = {"wasm32": "wasm32-unknown-unknown", "wasm64": "wasm64-unknown-unknown"}
# A platform's CPU as `jacket` names it, where generate.py names it otherwise.
PLATFORM_CPUS = {"ppc64": "powerpc64"}


def of_cpus(texts: dict[str, str]) -> str:
    """One text for the declarations of several CPUs, by CPU.

    >>> of_cpus({"x64": "A :: 1;\\n", "arm64": "A :: 1;\\n"})
    'A :: 1;\\n'
    >>> print(of_cpus({"x64": "A :: 8;\\n", "arm64": "A :: 8;\\n", "x86": "A :: 4;\\n"}), end="")
    #if ARCHITECTURE == .X86 {
        A :: 4;
    } else {
        A :: 8;
    }
    """
    if len(set(texts.values())) == 1:
        return next(iter(texts.values()))
    order = [cpu for cpu in generate.CPU_ORDER if cpu in texts]
    return merge_systems.merge(texts, order=order, conditions=generate.CPU_CONDITIONS)


def apart(readings: dict[str, dict[str, str]]) -> list[str]:
    """The names of the files that differ between `readings`, each a folder of text: only declarations may."""
    first = next(iter(readings.values()))
    if any(files.keys() != first.keys() for files in readings.values()):
        raise ValueError("the platforms do not have the same files")
    names = [name for name in first if any(files[name] != first[name] for files in readings.values())]
    if any(is_module(name) or not name.endswith(".jai") for name in names):
        raise ValueError("the files beside the declarations are not the same for every platform")
    return names


def folded(readings: dict[str, dict[str, str]]) -> dict[str, str]:
    """One folder of text from that of each CPU."""
    differing = apart(readings)
    return next(iter(readings.values())) | {
        name: of_cpus({cpu: files[name] for cpu, files in readings.items()}) for name in differing}


def of_systems(texts: dict[str, dict[str, str]]) -> dict[str, str]:
    """One folder of text from that of each system.

    >>> built = {"module.jai": '// H\\n\\n#load "declarations.jai";\\n', "declarations.jai": "a"}
    >>> found = of_systems({"linux": built, "windows": built | {"declarations.jai": "b"}})
    >>> sorted(found)
    ['declarations/linux.jai', 'declarations/windows.jai', 'module.jai']
    >>> print(found["module.jai"], end="")
    // H
    <BLANKLINE>
    #if OS == .WINDOWS {
        #load "declarations/windows.jai";
    } else {
        #load "declarations/linux.jai";
    }
    """
    differing = apart(texts)
    first = next(iter(texts.values()))
    if not differing:
        return first
    # macOS is last, so its text serves the other Apple systems.
    systems = sorted(texts, key=["windows", "linux", "macos"].index)

    def of(name: str, system: str) -> str:
        return f"{name.removesuffix('.jai')}/{system}.jai"

    def choice(module: str, load: re.Match) -> str:
        loaded = target(module, load[1])
        if loaded not in differing:
            return load[0]
        *tested, last = systems
        return chosen(load[1], [(system, of(loaded, system)) for system in tested], of(loaded, last))

    found = {name: LOAD.sub(lambda load: choice(name, load), text) if is_module(name) else text
             for name, text in first.items() if name not in differing}
    return found | {of(name, system): texts[system][name] for name in differing for system in systems}


def module_of(recipe: str) -> str:
    return tomllib.loads((recipe_tests.RECIPES / f"{recipe}.toml").read_text(encoding="utf-8"))["module"]


def default_version(recipe: str) -> str:
    return tomllib.loads((recipe_tests.RECIPES / f"{recipe}.toml").read_text(encoding="utf-8"))["default"]


def source_revision(recipe: str) -> str:
    """The commit or tag of the source of the recipe's default version.

    >>> source_revision("xxhash")
    'v0.7.0'
    >>> source_revision("stb_image_write") == pinned_revision("stb_image_write")
    True
    """
    data = tomllib.loads((recipe_tests.RECIPES / f"{recipe}.toml").read_text(encoding="utf-8"))
    version = data["versions"][data["default"]]
    if isinstance(version, dict) and "commit" in version:
        return version["commit"]
    return data["source"]["tag"].replace("{version}", data["default"])


def pinned_revision(library: str) -> str:
    """The revision of the source that `native-libs` builds `library` from."""
    manifest = Manifest()
    return manifest.pin(manifest.libraries()[library]["source"])["revision"]


def made(recipe: str, filled: Path) -> dict[str, str]:
    """The files of the text of `recipe` from the folder `filled`, which holds its builds by platform."""
    module, library = module_of(recipe), LIBRARIES[recipe].library
    # By system, then by CPU. A library jacket builds reads the same on every system it is filled on.
    readings: dict[str, dict[str, dict[str, str]]] = {}
    for folder in recipe_tests.built_modules(filled):
        if folder.name != module:
            continue
        system, cpu = folder.relative_to(filled).parts[0].rsplit("-", 1)
        cpu = PLATFORM_CPUS.get(cpu, cpu)
        if system != "wasm" and library is not None:
            system = ""
        text = written(folder, library)
        if LIBRARIES[recipe].linked:
            text = without_helpers(recipe, text)
        if readings.setdefault(system, {}).setdefault(cpu, text) != text:
            raise ValueError(f"the declarations of {module} are not the same for every platform")
    wasm = readings.pop("wasm", None)
    if not readings:
        raise ValueError(f"{filled} has no {module}")
    # The host's one build stands for both 64-bit CPUs, so the same text comes from either.
    for cpus in readings.values():
        for one, other in (("x64", "arm64"), ("arm64", "x64")):
            if one in cpus:
                cpus.setdefault(other, cpus[one])
    found = of_systems({system: folded(cpus) for system, cpus in readings.items()})
    if wasm is not None:
        found["declarations/wasm.jai"] = folded(wasm)["declarations.jai"]
    return found


def others(name: str, system: str, own: tuple[str, ...]) -> bool:
    """Whether only a system other than `system` can write the file `name`.

    >>> [others(name, "linux", ("windows",)) for name in ("module.jai", "declarations.jai", "declarations/windows.jai")]
    [False, False, True]
    >>> [others(name, "windows", ("windows",)) for name in ("module.jai", "declarations.jai", "declarations/windows.jai")]
    [False, True, False]
    """
    if not name.endswith(".jai") or is_module(name):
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


def big_endian_stubs(folder: Path) -> None:
    """Gives the glibc headers of little-endian PowerPC, in `folder`, the file a big-endian read includes.

    Each ABI has a list of the functions its glibc does not implement, which declares nothing.
    """
    (folder / "stubs-64-v1.h").write_bytes((folder / "stubs-64-v2.h").read_bytes())


def stand_ins(recipe: str) -> bool:
    """Whether the recipe has stand-ins for the system's headers, so any machine reads them for any system."""
    return "system-headers" in tomllib.loads(
        (recipe_tests.RECIPES / f"{recipe}.toml").read_text(encoding="utf-8"))["bindings"]


# The CPU whose reading stands for a system's own file.
OWN_TRIPLES = {"linux": "x86_64-unknown-linux-gnu", "windows": "x86_64-pc-windows-msvc", "macos": "aarch64-apple-darwin"}


def of_other_systems(recipe: str, jacket: Path, work: Path, system: str) -> dict[str, str]:
    """The files of the other systems that have their own and that `system` can read, by name."""
    library, own, _, _ = LIBRARIES[recipe]
    if library is None or not stand_ins(recipe):
        return {}
    found = {}
    for other in own:
        if other != system:
            out = work / f"{recipe}-{other}"
            recipe_tests.fill(jacket, out, recipe, declarations=(OWN_TRIPLES[other],))
            texts = of_system(made(recipe, out), other, own)
            found |= {name: text for name, text in texts.items() if name.endswith(f"/{other}.jai")}
    return found


def without_helpers(recipe: str, texts: dict[str, str]) -> dict[str, str]:
    """The files `texts` without the helpers of the recipe, and without the lines that load them."""
    bindings = tomllib.loads((recipe_tests.RECIPES / f"{recipe}.toml").read_text(encoding="utf-8"))["bindings"]
    helpers = {name for table in (bindings, *bindings.values()) if isinstance(table, dict)
               for name in table.get("helpers", [])}
    loads = {f'#load "{name}";\n' for name in helpers}
    return {name: "".join(line for line in text.splitlines(keepends=True) if line not in loads)
            for name, text in texts.items() if name not in helpers}


def read_other_cpus(recipe: str, jacket: Path, out: Path, system: str) -> None:
    """Adds to `out` the declarations of `recipe` for the CPUs no release build covers, when `system` writes them."""
    library, own, wasm, linked = LIBRARIES[recipe]
    # WebAssembly reads the same on every system, and `module.jai` loads its file beside a system's own.
    if wasm:
        recipe_tests.fill(jacket, out, recipe, declarations=tuple(WASM.values()))
    if system in own:
        return
    # A recipe with stand-ins for the system's headers needs no C library of the CPU.
    stood_in = stand_ins(recipe)
    for cpu in CPUS:
        triple, multiarch, _ = generate.LINUX_CPUS[cpu]
        # jaic names the big-endian PowerPC, which lays its records out as the little-endian one read here does.
        triple = triple.replace("powerpc64le-", "powerpc64-")
        environment = {}
        if not stood_in:
            sysroot = generate.debian_sysroot(Manifest().pin("debian_sysroot"), cpu, multiarch)
            if cpu == "powerpc64":
                big_endian_stubs(sysroot / "usr/include/gnu")
            environment = {"JAIC_SYSROOT": str(sysroot)}
        recipe_tests.fill(jacket, out, recipe, own=lambda _: environment, declarations=(triple,))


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
            jacket = (args.jacket or cargo_binary("jacket")).resolve()
            linked = LIBRARIES[recipe].linked
            # Headers that stand-ins serve read the same anywhere, so every machine stands for Linux.
            host = "linux" if linked else system
            # `wchar_t` is unsigned on 64-bit ARM, so it is read beside x86-64.
            read = (OWN_TRIPLES[host], "aarch64-unknown-linux-gnu") if linked else ()
            # A folder to itself: a recipe that needs another fills that one too, for its own targets.
            out = Path(work) / recipe
            recipe_tests.fill(jacket, out, recipe, declarations=read)
            read_other_cpus(recipe, jacket, out, host)
            folder, own = DEFAULTS / module_of(recipe), LIBRARIES[recipe].own
            texts = of_system(made(recipe, out), host, own)
            others_read = of_other_systems(recipe, jacket, Path(work), host)
            texts |= others_read
            # A system's file that was read here is compared too.
            apart_from_here = tuple(o for o in own if not any(name.endswith(f"/{o}.jai") for name in others_read))
            texts = {name: text for name, text in texts.items() if not others(name, host, apart_from_here)}
            have = held(ROOT / folder, host, apart_from_here)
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
