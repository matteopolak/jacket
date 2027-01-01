#!/usr/bin/env python3
"""Test library recipes against their upstream releases: fetch, check the hash, generate, check the record layouts,
compile, link and run `recipes/tests/<name>.jai` (with `<name>-*.jai` there and in `recipes/<name>-*/tests/`), both
built and interpreted. On Linux a recipe that lists `wasm` runs its program there too, under node 24. A program that
imports another recipe's module gets that recipe's default version too. Where a library is the system's own and
another system can read its declarations, they are generated and checked for each of its targets, and on a Mac against
the headers of the installed SDK (sdk_check.py).

    python3 tools/bindings/recipe_tests.py lz4@1.9.4    # one version
    python3 tools/bindings/recipe_tests.py raylib lz4   # every version the recipes list
    python3 tools/bindings/recipe_tests.py --new        # each upstream's newest release, when the recipe lacks it
    python3 tools/bindings/recipe_tests.py --fill DIR   # build every default version into DIR, as a release ships them
    python3 tools/bindings/recipe_tests.py metal --fill bindings   # that of one recipe
    python3 tools/bindings/recipe_tests.py --filled     # that a filled installation needs no generator or download

On Linux `--filled` also fails when two static libraries define one symbol, which a program cannot link.

It needs a built `jacket` and `jaic` (`--jacket`, else `$CARGO_TARGET_DIR/debug`) and LLVM for the bindings
generator, which it compiles first unless `JACKET_BINDGEN` names one. Docs: docs/tools/recipes.md.

Exit status: 0 everything passed, 1 a version failed. With `--new` an upstream that cannot be read is named in the
report and does not fail the run.
"""

import argparse
import functools
import json
import operator
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Callable

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bindings import build_generator, sdk_check
from bindings.sources import git_lookup, version_key
from toolkit.host import exe_name
from toolkit.process import run_tree
from toolkit.repo import ROOT, cargo_binary
import tomllib

RECIPES = ROOT / "tools/bindings/recipes"
# A change under one of these can change what any recipe builds.
SHARED = (
    "tools/bindings/generator/",
    "tools/bindings/recipe_tests.py",
    "tools/bindings/build_generator.py",
    "tools/bindings/default_declarations.py",
    "stdlib/Bindings_Generator/",
    "stdlib/internal/developer-tools/",
    "crates/jacket/src/recipe/",
    "crates/jacket/src/dep/",
    ".github/workflows/recipes.yml",
)
# How many machines of a platform share the recipes of a run (recipes.yml).
GROUPS = 4
# The seconds one command may take, and so the building of one library.
LIMIT = 1200
# Where the generator is compiled when none is named.
GENERATOR = ROOT / ".work/recipes/generator"
# The standard library modules that import a recipe's library. Their programs are in `recipes/<name>-<module>/tests/`,
# a test root of its own, which tools/ci/stdlib_coverage.sh also runs.
IMPORTERS = {"metal": ("stdlib/Metal/",), "sdl3": ("stdlib/Extensions/Audio/",)}
# The recipes whose headers do not name the release, so their test program cannot print it.
UNVERSIONED = {"cgltf", "dxc", "evdev", "gamenetworkingsockets", "gl", "jolt", "ktx", "mbedtls", "metal", "mojoshader", "ogg", "ozz-animation",
               "pl_mpeg", "recast",
               "renderdoc", "sokol", "spirv-cross", "spirv-reflect", "stb", "stb_image", "stb_image_resize",
               "stb_image_write", "stb_vorbis", "tracy", "vma", "x11"}
# The recipes whose headers name the release without its patch number.
PATCH_UNNAMED = {"meshoptimizer"}
# The functions a header declares that the library has not on Linux, by how they start: another system's, or the
# program's own.
ELSEWHERE = {"mojoshader": ("MOJOSHADER_d3d11", "MOJOSHADER_sdl"), "sdl2": ("SDL_main",)}
# How the versions of a recipe start whose upstream goes on to a major version with another interface: SDL 3 has a recipe
# of its own, and the patch and C files of `mbedtls` are for the long-term 3.6.
SERIES = {"mbedtls": "3.", "sdl2": "2."}
# Major versions of one library that name their functions alike, so a program links one of them.
ONE_OF = (frozenset({"sdl2", "sdl3"}),)
HOST = {"darwin": "macos", "win32": "windows"}.get(sys.platform, "linux")
# What a recipe with no `systems` builds for.
SYSTEMS = ["macos", "linux", "windows"]
# The WebAssembly targets of a test project, which `jacket run` starts under node.
WASM_TARGETS = {"wasi32": "wasm32-wasi", "wasi64": "wasm64-wasi"}
# The targets a recipe is checked for on every machine when its declarations need neither their SDK nor a compiler.
TARGETS = {
    "macos": ("aarch64-apple-macosx11.0", "x86_64-apple-macosx11.0"),
    "ios": ("arm64-apple-ios16.0", "arm64-apple-ios-simulator", "x86_64-apple-ios-simulator"),
    "linux": ("x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu", "i686-unknown-linux-gnu",
              "s390x-unknown-linux-gnu"),
    "windows": ("x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc", "x86_64-pc-windows-gnu"),
}


# The targets above that a release holds no `bindings/<platform>/` for: there it has only `bindings/any/`.
NOT_RELEASED = ("i686-unknown-linux-gnu", "s390x-unknown-linux-gnu", "x86_64-pc-windows-gnu")


@dataclass
class Recipe:
    name: str
    repository: str
    # Empty for a project that tags no releases: its versions are commits.
    tag: str
    separator: str
    versions: list[str]
    systems: list[str]
    # The library is the system's, so jacket compiles nothing for it.
    of_system: bool
    license: tuple[str, ...] = ()
    # The library is the one its project publishes, whose hashes each version lists.
    prebuilt: bool = False

    @property
    def targets(self) -> list[str]:
        """The targets it is checked for besides being run on this machine."""
        return [target for system in self.systems for target in TARGETS.get(system, ())] if self.of_system else []

    def tested_on(self, system: str) -> bool:
        """Whether `system` builds the library, or reads the declarations of a library of another system."""
        return self.of_system or system in self.systems


def names_system_library(bindings: dict) -> bool:
    """Whether `[bindings]`, or its table for one of the systems, names a library of the system."""
    tables = [bindings, *(value for value in bindings.values() if isinstance(value, dict))]
    return any("system-library" in table for table in tables)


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


def load(name: str, version: str = "") -> Recipe:
    """The recipe `name` as it is for `version`, or for the default version, which an installation ships."""
    data = tomllib.loads((RECIPES / f"{name}.toml").read_text(encoding="utf-8"))
    data = of_version(data, version or data["default"])
    source = data["source"]
    versions = sorted(data.get("versions", {}), key=version_key)
    return Recipe(name, source["repository"], source.get("tag", ""), source.get("separator", ""), versions,
                  data.get("systems", SYSTEMS), names_system_library(data["bindings"]),
                  tuple(source.get("license", ())), "prebuilt" in data.get("build", {}))


def names() -> list[str]:
    return sorted(path.stem for path in RECIPES.glob("*.toml"))


def affected(changed: list[str], recipes: list[str]) -> list[str]:
    """The recipes a change to the files `changed` can break.

    >>> affected(["tools/bindings/recipes/raylib.toml", "README.md"], ["lz4", "raylib"])
    ['raylib']
    >>> affected(["tools/bindings/recipes/lz4.toml"], ["lz4", "raylib"])
    ['lz4', 'raylib']
    >>> affected(["tools/bindings/generator/engine.jai"], ["lz4", "raylib"])
    ['lz4', 'raylib']
    >>> affected(["tools/bindings/recipes/vulkan/system.h"], ["raylib", "vulkan"])
    ['vulkan']
    >>> affected(["bindings/any/Extensions/Bindings/XxHash/declarations.jai"], ["raylib", "vulkan", "xxhash"])
    ['raylib', 'xxhash']
    """
    if any(path.startswith(SHARED) for path in changed):
        return recipes
    found, known = [], modules()
    for name in recipes:
        own = (f"tools/bindings/recipes/{name}.", f"tools/bindings/recipes/tests/{name}.",
               f"tools/bindings/recipes/tests/{name}-", f"tools/bindings/recipes/{name}-", f"tools/bindings/recipes/{name}/")
        text = tuple(f"bindings/any/Extensions/Bindings/{module}/" for module, recipe in known.items() if recipe == name)
        if any(path.startswith(own + text + IMPORTERS.get(name, ())) for path in changed):
            found.append(name)
    # A recipe whose test programs link another is run when that one changes.
    return [name for name in recipes if name in found or set(imported(name, known)) & set(found)]


def groups(recipes: list[str], count: int = GROUPS) -> list[str]:
    """`recipes` dealt into at most `count` groups, each a line of names that is this script's arguments.

    >>> groups(["a", "b", "c", "d", "e"], 2)
    ['a c e', 'b d']
    >>> groups(["a"], 2)
    ['a']
    """
    return [" ".join(recipes[k::count]) for k in range(min(count, len(recipes)))]


def programs(recipe: str) -> list[Path]:
    """The test programs of `recipe`: its own, which also prints the version, then the others."""
    folder = RECIPES / "tests"
    # `sdl3-image.jai` is the program of the recipe of that name, not one of `sdl3`'s.
    others = [path for path in folder.glob(f"{recipe}-*.jai") if not (RECIPES / f"{path.stem}.toml").is_file()]
    others += RECIPES.glob(f"{recipe}-*/tests/*.jai")
    return [folder / f"{recipe}.jai", *sorted(others, key=lambda path: path.name)]


def modules() -> dict[str, str]:
    """Each recipe's module, and the recipe."""
    return {tomllib.loads((RECIPES / f"{name}.toml").read_text(encoding="utf-8"))["module"]: name for name in names()}


def imported(recipe: str, known: dict[str, str]) -> list[str]:
    """The other recipes whose modules the test programs of `recipe` import.

    >>> imported("raylib", modules())
    ['glfw', 'lz4', 'stb', 'xxhash']
    >>> imported("lz4", modules())
    []
    """
    found = set()
    for program in programs(recipe):
        for module in re.findall(r'"Extensions/Bindings/(\w+)"', program.read_text(encoding="utf-8")):
            found.add(known.get(module, recipe))
    return sorted(found - {recipe})


def clashes(defined: dict[str, set[str]]) -> list[str]:
    """What two libraries both define, given each recipe's global symbols; `ONE_OF` lists the ones that may."""
    owners: dict[str, list[str]] = {}
    for name, symbols in sorted(defined.items()):
        for symbol in symbols:
            owners.setdefault(symbol, []).append(name)
    return sorted(f"{' and '.join(names)} both define {symbol}" for symbol, names in owners.items()
                  if len(names) > 1 and not any(one_of.issuperset(names) for one_of in ONE_OF))


def defined_symbols(filled: Path) -> dict[str, set[str]]:
    """The global symbols of each static library under `filled`; weak ones, of which a linker keeps one, are left out."""
    known = modules()
    found = {}
    for module in built_modules(filled):
        for library in module.glob("*.a"):
            lines = [line.split() for line in run(["nm", "-g", "--defined-only", library]).splitlines()]
            found[known[module.name]] = {line[2] for line in lines if len(line) == 3 and line[1] not in "WwVvu"}
    return found


def newest_release(recipe: Recipe, lookup=git_lookup) -> str:
    """The version of the newest tag of the recipe's repository that is spelled like a release, in the recipe's `SERIES`."""
    first, *rest = [re.escape(part) for part in recipe.tag.split("{version}")]
    numbers = rf"\d+(?:{re.escape(recipe.separator or '.')}\d+)*"
    # A tag that names the version again names the same one.
    pattern = re.compile(rf"{first}({numbers})" + r"\1".join(rest))
    found = [match[1] for tag in lookup(recipe.repository, "tags") if (match := pattern.fullmatch(tag))]
    dotted = [version.replace(recipe.separator, ".") if recipe.separator else version for version in found]
    series = [version for version in dotted if version.startswith(SERIES.get(recipe.name, ""))]
    if not series:
        raise LookupError(f"{recipe.repository} has no tag like {recipe.tag}")
    return max(series, key=version_key)


def printed_version_matches(output: str, version: str, patch: bool = True) -> bool:
    """Whether the test program's `version` line names `version`; a header may leave out a zero patch. Without `patch`,
    the line names the major and minor numbers only. The headers of a commit name the release before it or the next one.

    >>> printed_version_matches("version 4.5\\nok\\n", "4.5.0")
    True
    >>> printed_version_matches("version 1.9.4\\nok\\n", "1.9.3")
    False
    >>> [printed_version_matches("version 1.1\\nok\\n", of, patch=False) for of in ("1.1", "1.1.1", "1.2")]
    [True, True, False]
    >>> printed_version_matches("version 2.15.0\\nok\\n", "2.15.1-d23519ac")
    True
    >>> [printed_version_matches(f"version {said}\\nok\\n", "1.93.2-0774d981") for said in ("1.93.2 WIP", "1.93.0")]
    [True, False]
    """
    said = re.search(r"^version (\S+)", output, re.MULTILINE)
    release, commit, _ = version.partition("-")
    if commit:
        *start, last = release.split(".")
        before = ".".join([*start, str(int(last) - 1)])
        return any(printed_version_matches(output, named, patch) for named in (release, before))
    if not patch:
        return bool(said) and said[1].split(".") == version.split(".")[:2]
    return bool(said) and (version == said[1] or version == said[1] + ".0")


def exactly(version: str) -> str:
    """The range that only `version` is in: a part it leaves out is zero, not any.

    >>> exactly("27"), exactly("4.5"), exactly("1.9.4")
    ('=27.0.0', '=4.5.0', '=1.9.4')
    """
    return "=" + ".".join([*version.split("."), "0", "0"][:max(3, version.count(".") + 1)])


class Failed(Exception):
    pass


def run(command: list, **options) -> str:
    """The output of `command`; a failure carries it."""
    # `run_tree` so that a command stopped for its time takes the compilers it started with it.
    done = run_tree([str(part) for part in command], capture_output=True, text=True, encoding="utf-8",
                    errors="replace", timeout=LIMIT, **options)
    if done.returncode:
        raise Failed(f"`{' '.join(str(part) for part in command)}` exited {done.returncode}\n{done.stdout}{done.stderr}")
    return done.stdout


def test_program(jacket: Path, project: Path, environment: dict, recipe: Recipe, program: Path,
                 version: str = "", synced: str = "") -> None:
    """Runs `program` in `project` where the library is this system's, and checks it for the recipe's other targets.
    Its output must name `version`, and each `jacket dep sync` must say `synced`."""
    def jacket_run(*arguments: str) -> str:
        return run([jacket, *arguments], cwd=project, env=environment)

    # The standard library's import of a module with declarations in `bindings/any/` needs no entry: with none there is
    # nothing to fetch, so `sync` names no library.
    unlisted = program.stem.endswith("-stdlib") and shipped_for_any_target(recipe)

    def sync(*arguments: str) -> None:
        said = jacket_run("dep", "sync", *arguments)
        if synced not in said and not (unlisted and "no dependencies" in said):
            raise Failed(f"{program.name}: `jacket dep sync` did not say `{synced}`:\n{said}")

    shutil.copy2(program, project / "main.jai")
    if HOST in recipe.systems:
        sync()
        # Built, so the static library links; then interpreted, so the shared one loads.
        for arguments in (("run", "main.jai"), ("run", "-interp", "main.jai")):
            output = jacket_run(*arguments)
            named = not version or program.stem != recipe.name or recipe.name in UNVERSIONED \
                or printed_version_matches(output, version, patch=recipe.name not in PATCH_UNNAMED)
            if "ok" not in output.split() or not named:
                raise Failed(f"{program.name}: `jacket {' '.join(arguments)}` printed:\n{output}")
    for target in recipe.targets:
        if synced != "shipped" or target not in NOT_RELEASED:
            sync("--target", target)
        elif not shipped_for_any_target(recipe):
            continue
        # Every declaration, so each layout assert is evaluated.
        jacket_run("check", "-no_dce", "--target", target, "main.jai")


def test_wasm(jacket: Path, project: Path, environment: dict, recipe: Recipe) -> None:
    """Builds the recipe's own program and its library for WebAssembly at both memory widths, and runs them."""
    shutil.copy2(programs(recipe.name)[0], project / "main.jai")
    for target in WASM_TARGETS:
        run([jacket, "dep", "sync", "--target", target], cwd=project, env=environment)
        output = run([jacket, "run", "--target", target, "main.jai"], cwd=project, env=environment)
        if "ok" not in output.split():
            raise Failed(f"{recipe.name}: `jacket run --target {target}` printed:\n{output}")


def shipped_for_any_target(recipe: Recipe) -> bool:
    """Whether an installation holds declarations of the recipe's module in `bindings/any/`."""
    module = tomllib.loads((RECIPES / f"{recipe.name}.toml").read_text(encoding="utf-8"))["module"]
    return (ROOT / "bindings/any/Extensions/Bindings" / module / "module.jai").is_file()


def built_modules(root: Path) -> list[Path]:
    """The folders of the generated modules under `root`."""
    return sorted(path.parent for path in root.glob("**/Extensions/Bindings/*/module.jai"))


def foreign_names(text: str, library: str) -> set[str]:
    r"""The symbols of `library` that the declarations `text` name.

    >>> sorted(foreign_names('a :: () -> void #c_call #foreign lib;\n b :: () -> s32 #cpp_method #foreign lib "_ZN1BC1Ei";\n'
    ...                      'c :: () -> void #c_call #foreign other;', "lib"))
    ['_ZN1BC1Ei', 'a']
    """
    pattern = rf'^\s*(\w+) :: [^\n]*#foreign {re.escape(library)}(?: "([^"]+)")?;'
    return {symbol or name for name, symbol in re.findall(pattern, text, re.MULTILINE)}


def check_symbols(recipe: Recipe, module: Path) -> None:
    """The shared library has a symbol for every function the module names. It is read on Linux, whose `nm` lists what a
    shared library exports."""
    library = tomllib.loads((RECIPES / f"{recipe.name}.toml").read_text(encoding="utf-8"))["bindings"].get("library")
    # A recipe of types alone has none, and names no function.
    if library is None:
        return
    listed = run(["nm", "-D", "--defined-only", next(module.glob("*.so"))])
    exported = {line.split()[-1].partition("@")[0] for line in listed.splitlines()}
    named = set()
    for file in module.glob("*.jai"):
        named |= foreign_names(file.read_text(encoding="utf-8"), library)
    missing = sorted(name for name in named - exported if not name.startswith(ELSEWHERE.get(recipe.name, ())))
    if missing:
        raise Failed(f"the library of {recipe.name} has no symbol for: {', '.join(missing)}")


def check_licenses(recipe: Recipe, module: Path) -> None:
    """The licence texts of the library's own source are beside its module, wherever that is shipped."""
    for name in recipe.license:
        text = module / name.replace("/", "-")
        if not text.is_file() or not text.read_text(encoding="utf-8", errors="replace").strip():
            raise Failed(f"{module} has no {text.name}, the licence of {recipe.name}")


def check_sdk(jacket: Path, project: Path, environment: dict, recipe: Recipe, version: str,
              headers: Path, work: Path) -> list[str]:
    """Checks the declarations of `recipe` for each target against the SDK's headers; returns what was checked. `work`
    is a folder outside `project`, whose every program `jacket dep sync` builds the libraries of."""
    recipes = work / "sdk-recipes"
    shutil.copytree(RECIPES, recipes)
    text = (RECIPES / f"{recipe.name}.toml").read_text(encoding="utf-8")
    stand_in = (RECIPES / tomllib.loads(text)["bindings"]["system-headers"]["file"]).read_text(encoding="utf-8")
    (recipes / f"{recipe.name}.toml").write_text(sdk_check.with_sdk_headers(text, stand_in), encoding="utf-8")

    def declarations(target: str, name: str, **changed: str) -> str:
        cache = work / name / target
        run([jacket, "dep", "sync", "--target", target], cwd=project,
            env=environment | {"XDG_CACHE_HOME": str(cache)} | changed)
        (module,) = built_modules(cache)
        check_licenses(load(recipe.name, version), module)
        return (module / "declarations.jai").read_text(encoding="utf-8")

    said, problems = [], []
    for target in recipe.targets:
        ours = declarations(target, "cache")
        try:
            said.append(sdk_check.check_records(headers, ours, target, work))
        except ValueError as error:
            problems.append(str(error))
        try:
            theirs = declarations(target, "sdk-cache", JACKET_RECIPES=str(recipes))
        except Failed as error:
            problems.append(str(error))
            continue
        difference = sdk_check.different_from_sdk(ours, theirs)
        if difference:
            problems.append(f"{target}: the SDK's headers give other declarations than `system-headers`:\n{difference}")
    if problems:
        raise Failed("\n".join(problems))
    return said


def test_version(jacket: Path, environment: dict, recipe: Recipe, version: str) -> str:
    """Builds `version` in a project of its own and runs the test program; returns the archive's sha256."""
    with tempfile.TemporaryDirectory(prefix=f"recipe-{recipe.name}-") as folder:
        project = Path(folder)
        runner = f"node --no-warnings {ROOT.as_posix()}/tools/wasi_run.ts {{exe}}"
        targets = "".join(f'\n[target.{name}]\ntriple = "{triple}"\nrunner = "{runner}"\n'
                          for name, triple in WASM_TARGETS.items())
        (project / "jacket.toml").write_text(
            f'[package]\nname = "recipe-test"\n\n[resolver]\nmin-release-age = "0"\n{targets}', encoding="utf-8")
        # `jacket dep` works in a git repository.
        run(["git", "init", "-q", project])
        run([jacket, "dep", "add", f"{recipe.name}@{exactly(version)}"], cwd=project, env=environment)
        # A recipe's dependencies are added with it.
        added = tomllib.loads((project / "jacket.toml").read_text(encoding="utf-8"))["dependencies"]
        for other in set(imported(recipe.name, modules())) - set(added):
            default = tomllib.loads((RECIPES / f"{other}.toml").read_text(encoding="utf-8"))["default"]
            run([jacket, "dep", "add", f"{other}@{exactly(default)}"], cwd=project, env=environment)
        for program in programs(recipe.name):
            test_program(jacket, project, environment, recipe, program, version)
        if HOST == "linux" and not recipe.of_system:
            # The record of the build (`jacket_config::bindings::Built`), whose last line is its folder.
            (record,) = project.glob(f"modules/.bindings/{recipe.name}/*/built")
            (module,) = built_modules(Path(record.read_text(encoding="utf-8").splitlines()[-1]))
            check_symbols(recipe, module)
        # Linux's packages of LLVM have `wasm-ld`.
        if HOST == "linux" and "wasm" in recipe.systems:
            test_wasm(jacket, project, environment, recipe)
        headers = RECIPES / "tests" / f"{recipe.name}.sdk.mm"
        if HOST == "macos" and headers.is_file():
            with tempfile.TemporaryDirectory(prefix="recipe-sdk-") as work:
                print("\n".join(check_sdk(jacket, project, environment, recipe, version, headers, Path(work))), flush=True)
        entry = tomllib.loads((project / "jacket.toml").read_text(encoding="utf-8"))["dependencies"][recipe.name]
        return entry.get("sha256", "")


@functools.cache
def generator(jaic: Path) -> Path:
    """The bindings generator compiled by `jaic`, which every fill of this process uses."""
    return build_generator.build(jaic, GENERATOR)


def fill(jacket: Path, out: Path, *recipes: str, limit: float = LIMIT,
         own: Callable[[str], dict[str, str]] = lambda name: {}, declarations: tuple[str, ...] = ()) -> None:
    """Builds the default version of `recipes`, or of every recipe, into `out`, the `bindings/` of an installation.

    One `jacket dep fill` per recipe, each with its own `limit`, so the time allowed does not shrink as recipes are
    added; its output goes straight to this process's, and a library another one needs comes from the cache. `own`
    gives the variables that only one recipe's `jacket` has. With `declarations`, only the declarations read for
    those target triples are written. A recipe that fails does not stop the others, so one run names them all.
    """
    environment = dict(os.environ)
    if "JACKET_BINDGEN" not in environment:
        environment["JACKET_BINDGEN"] = str(generator(jacket.parent / exe_name("jaic")))
    failures = []
    for name in recipes or names():
        print(f"filling {name}", flush=True)
        started = time.monotonic()
        try:
            only = [word for triple in declarations for word in ("--declarations", triple)]
            done = run_tree([str(jacket), "dep", "fill", name, "--out", str(out.resolve()), *only], env=environment | own(name),
                            timeout=limit)
        except subprocess.TimeoutExpired:
            failures.append(f"filling {name} took more than {limit:g} s")
            continue
        if done.returncode:
            failures.append(f"filling {name} failed: `jacket dep fill {name}` exited {done.returncode}")
            continue
        print(f"filled {name} in {time.monotonic() - started:.0f} s", flush=True)
    if failures:
        raise Failed("\n".join(failures))


def test_filled(jacket: Path) -> list[str]:
    """Fills the checkout's `bindings/<platform>/`, then runs every recipe's test programs with no entry, no generator and an
    empty cache, as a user of a release does; returns the report's lines."""
    filled = ROOT / "bindings"
    there = [str(folder) for folder in filled.glob("*") if folder.name != "any"]
    if there:
        raise Failed(f"{', '.join(there)} is there already; remove it first")
    lines = []
    try:
        fill(jacket, filled)
        # ELF tells a weak definition from a strong one by its letter, which Mach-O's `nm` does not.
        if HOST == "linux":
            found = clashes(defined_symbols(filled))
            if found:
                raise Failed("a program cannot link both of these libraries:\n" + "\n".join(found[:40])
                             + f"\n{len(found)} in all")
            lines.append("- no two static libraries define one symbol")
        with tempfile.TemporaryDirectory(prefix="recipe-filled-") as work:
            project, cache = Path(work) / "project", Path(work) / "cache"
            project.mkdir()
            (project / "jacket.toml").write_text("", encoding="utf-8")
            run(["git", "init", "-q", project])
            # A generator that is not there and an empty cache: anything not shipped fails.
            environment = dict(os.environ, JACKET_BINDGEN=str(cache / "no-generator"), XDG_CACHE_HOME=str(cache),
                               LOCALAPPDATA=str(cache))
            environment.pop("JACKET_RECIPES", None)
            for name in names():
                recipe = load(name)
                if not recipe.tested_on(HOST):
                    lines.append(f"- {name}: does not build for {HOST}")
                    continue
                module = tomllib.loads((RECIPES / f"{name}.toml").read_text(encoding="utf-8"))["module"]
                shipped = [folder for folder in built_modules(filled) if folder.name == module]
                if not shipped:
                    raise Failed(f"{filled} has no {module}")
                for folder in shipped:
                    check_licenses(recipe, folder)
                for program in programs(name):
                    test_program(jacket, project, environment, recipe, program, synced="shipped")
                worked = "ran" if HOST in recipe.systems else "passed its checks"
                lines.append(f"- {name}: the shipped version {worked}")
                print(lines[-1], flush=True)
    finally:
        for folder in filled.glob("*"):
            if folder.name != "any":
                shutil.rmtree(folder, ignore_errors=True)
    return lines


def report(lines: list[str]) -> None:
    """Prints the lines, and adds them to the CI job's summary."""
    print("\n".join(lines))
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as out:
            out.write("\n".join(lines) + "\n")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("recipes", nargs="*", metavar="recipe", help="a recipe, or one version of it as NAME@VERSION")
    parser.add_argument("--new", action="store_true", help="test each upstream's newest release the recipe lacks")
    parser.add_argument("--fill", metavar="DIR", type=Path, help="build the default version of the recipes, or of every one, into DIR")
    parser.add_argument("--filled", action="store_true", help="test a filled installation without a generator")
    parser.add_argument("--jacket", type=Path, help="the jacket to test with; jaic is taken from beside it")
    parser.add_argument("--select", metavar="REF",
                        help="only print, as JSON, groups of the recipes that the changes since the commit REF can break")
    args = parser.parse_args()
    if args.select:
        changed = run(["git", "-C", ROOT, "diff", "--name-only", args.select, "HEAD"]).splitlines()
        print(json.dumps(groups(affected(changed, names()))))
        return 0
    jacket = (args.jacket or cargo_binary("jacket")).resolve()
    if args.fill:
        fill(jacket, args.fill, *args.recipes)
        return 0
    if args.filled:
        try:
            report(["## Shipped libraries", "", *test_filled(jacket)])
        except (Failed, subprocess.TimeoutExpired) as error:
            print(error, file=sys.stderr)
            return 1
        return 0
    if args.new == bool(args.recipes):
        parser.error("name a recipe, or pass --new")

    lines, failed, work = ["## Library recipes", ""], False, []
    if args.new:
        for name in names():
            recipe = load(name)
            if not recipe.tested_on(HOST):
                lines.append(f"- {name}: does not build for {HOST}")
                continue
            if not recipe.tag:
                lines.append(f"- {name}: upstream tags no releases")
                continue
            try:
                version = newest_release(recipe)
            except (LookupError, OSError, subprocess.TimeoutExpired) as error:
                lines.append(f"- {name}: upstream not read: {error}")
                continue
            if version in recipe.versions:
                lines.append(f"- {name}: {version} is the newest release and is listed")
            elif recipe.prebuilt:
                lines.append(f"- {name}: {version} is the newest release; list the hashes of its archives to test it")
            else:
                work.append((name, version))
    for name, _, version in (word.partition("@") for word in args.recipes):
        recipe = load(name)
        if recipe.tested_on(HOST):
            work += [(name, listed) for listed in ([version] if version else recipe.versions)]
        else:
            lines.append(f"- {name}: does not build for {HOST}")

    if work:
        environment = dict(os.environ, JACKET_RECIPES=str(RECIPES))
        if "JACKET_BINDGEN" not in environment:
            environment["JACKET_BINDGEN"] = str(generator(jacket.parent / exe_name("jaic")))
        for name, version in work:
            try:
                digest = test_version(jacket, environment, load(name), version)
            except (Failed, subprocess.TimeoutExpired) as error:
                failed = True
                lines.append(f"- {name} {version}: FAILED")
                print(f"--- {name} {version}\n{error}", file=sys.stderr, flush=True)
                continue
            ready = f', ready to add: `"{version}" = "{digest}"`' if args.new else ""
            lines.append(f"- {name} {version}: passed{ready}")
            print(lines[-1], flush=True)
    report(lines)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
