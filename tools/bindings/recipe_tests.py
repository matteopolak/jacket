#!/usr/bin/env python3
"""Test library recipes against their upstream releases: fetch, check the hash, generate, check the record layouts,
compile, link and run `recipes/tests/<name>.jai` (and `<name>-*.jai`), both built and interpreted.

    python3 tools/bindings/recipe_tests.py lz4 1.9.4    # one version
    python3 tools/bindings/recipe_tests.py raylib       # every version the recipe lists
    python3 tools/bindings/recipe_tests.py --new        # each upstream's newest release, when the recipe lacks it
    python3 tools/bindings/recipe_tests.py --fill DIR   # build every default version into DIR, as a release ships them
    python3 tools/bindings/recipe_tests.py --filled     # that a filled installation needs no generator or download

It needs a built `jacket` and `jaic` (`--jacket`, else `$CARGO_TARGET_DIR/debug`) and LLVM for the bindings
generator, which it compiles first unless `JACKET_BINDGEN` names one. Docs: docs/tools/recipes.md.

Exit status: 0 everything passed, 1 a version failed. With `--new` an upstream that cannot be read is named in the
report and does not fail the run.
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bindings import build_generator
from bindings.sources import git_lookup, version_key
from toolkit.host import exe_name
from toolkit.repo import ROOT, cargo_binary
import tomllib

RECIPES = ROOT / "tools/bindings/recipes"
# A change under one of these can change what any recipe builds.
SHARED = (
    "tools/bindings/generator/",
    "tools/bindings/recipe_tests.py",
    "tools/bindings/build_generator.py",
    "stdlib/Bindings_Generator/",
    "stdlib/internal/developer-tools/",
    "crates/jacket/src/recipe/",
    "crates/jacket/src/dep/",
    ".github/workflows/recipes.yml",
)
# Where the generator is compiled when none is named.
GENERATOR = ROOT / ".work/recipes/generator"
# The standard library modules that import a recipe's library; their tests are its `<name>-*.jai` programs.
IMPORTERS = {"sdl3": ("stdlib/Extensions/Audio/",)}


@dataclass
class Recipe:
    name: str
    repository: str
    tag: str
    separator: str
    versions: list[str]


def load(name: str) -> Recipe:
    data = tomllib.loads((RECIPES / f"{name}.toml").read_text(encoding="utf-8"))
    source = data["source"]
    versions = sorted(data.get("versions", {}), key=version_key)
    return Recipe(name, source["repository"], source["tag"], source.get("separator", ""), versions)


def names() -> list[str]:
    return sorted(path.stem for path in RECIPES.glob("*.toml"))


def affected(changed: list[str], recipes: list[str]) -> list[str]:
    """The recipes a change to the files `changed` can break.

    >>> affected(["tools/bindings/recipes/lz4.toml", "README.md"], ["lz4", "raylib"])
    ['lz4']
    >>> affected(["tools/bindings/generator/engine.jai"], ["lz4", "raylib"])
    ['lz4', 'raylib']
    """
    if any(path.startswith(SHARED) for path in changed):
        return recipes
    found = []
    for name in recipes:
        own = (f"tools/bindings/recipes/{name}.", f"tools/bindings/recipes/tests/{name}.",
               f"tools/bindings/recipes/tests/{name}-")
        if any(path.startswith(own + IMPORTERS.get(name, ())) for path in changed):
            found.append(name)
    return found


def programs(recipe: str) -> list[Path]:
    """The test programs of `recipe`: its own, which also prints the version, then the others."""
    folder = RECIPES / "tests"
    return [folder / f"{recipe}.jai", *sorted(folder.glob(f"{recipe}-*.jai"))]


def newest_release(recipe: Recipe, lookup=git_lookup) -> str:
    """The version of the newest tag of the recipe's repository that is spelled like a release."""
    prefix, suffix = recipe.tag.split("{version}")
    numbers = rf"\d+(?:{re.escape(recipe.separator or '.')}\d+)*"
    pattern = re.compile(f"{re.escape(prefix)}({numbers}){re.escape(suffix)}")
    found = [match[1] for tag in lookup(recipe.repository, "tags") if (match := pattern.fullmatch(tag))]
    if not found:
        raise LookupError(f"{recipe.repository} has no tag like {recipe.tag}")
    newest = max(found, key=version_key)
    return newest.replace(recipe.separator, ".") if recipe.separator else newest


def printed_version_matches(output: str, version: str) -> bool:
    """Whether the test program's `version` line names `version`; a header may leave out a zero patch.

    >>> printed_version_matches("version 4.5\\nok\\n", "4.5.0")
    True
    >>> printed_version_matches("version 1.9.4\\nok\\n", "1.9.3")
    False
    """
    said = re.search(r"^version (\S+)", output, re.MULTILINE)
    return bool(said) and (version == said[1] or version == said[1] + ".0")


class Failed(Exception):
    pass


def run(command: list, **options) -> str:
    """The output of `command`; a failure carries it."""
    done = subprocess.run([str(part) for part in command], capture_output=True, text=True, encoding="utf-8",
                          errors="replace", timeout=1200, **options)
    if done.returncode:
        raise Failed(f"`{' '.join(str(part) for part in command)}` exited {done.returncode}\n{done.stdout}{done.stderr}")
    return done.stdout


def test_version(jacket: Path, environment: dict, recipe: str, version: str) -> str:
    """Builds `version` in a project of its own and runs the test program; returns the archive's sha256."""
    with tempfile.TemporaryDirectory(prefix=f"recipe-{recipe}-") as folder:
        project = Path(folder)
        (project / "jacket.toml").write_text(
            '[package]\nname = "recipe-test"\n\n[resolver]\nmin-release-age = "0"\n', encoding="utf-8")
        # `jacket dep` works in a git repository.
        run(["git", "init", "-q", project])

        def jacket_run(*arguments: str) -> str:
            return run([jacket, *arguments], cwd=project, env=environment)

        jacket_run("dep", "add", f"{recipe}@={version}")
        for program in programs(recipe):
            shutil.copy2(program, project / "main.jai")
            jacket_run("dep", "sync")
            # Built, so the static library links; then interpreted, so the shared one loads.
            for arguments in (("run", "main.jai"), ("run", "-interp", "main.jai")):
                output = jacket_run(*arguments)
                named = program.stem != recipe or printed_version_matches(output, version)
                if "ok" not in output.split() or not named:
                    raise Failed(f"{program.name}: `jacket {' '.join(arguments)}` printed:\n{output}")
        entry = tomllib.loads((project / "jacket.toml").read_text(encoding="utf-8"))["dependencies"][recipe]
        return entry.get("sha256", "")


def fill(jacket: Path, out: Path) -> None:
    """Builds every recipe's default version into `out`, the `bindings/` of an installation."""
    environment = dict(os.environ)
    if "JACKET_BINDGEN" not in environment:
        environment["JACKET_BINDGEN"] = str(build_generator.build(jacket.parent / exe_name("jaic"), GENERATOR))
    print(run([jacket, "dep", "fill", "--out", out.resolve()], env=environment), end="")


def test_filled(jacket: Path) -> list[str]:
    """Fills the checkout's `bindings/`, then runs every recipe's test programs with no entry, no generator and an
    empty cache, as a user of a release does; returns the report's lines."""
    filled = ROOT / "bindings"
    if filled.exists():
        raise Failed(f"{filled} is there already; remove it first")
    lines = []
    try:
        fill(jacket, filled)
        with tempfile.TemporaryDirectory(prefix="recipe-filled-") as folder:
            project, cache = Path(folder) / "project", Path(folder) / "cache"
            project.mkdir()
            (project / "jacket.toml").write_text("", encoding="utf-8")
            run(["git", "init", "-q", project])
            # A generator that is not there and an empty cache: anything not shipped fails.
            environment = dict(os.environ, JACKET_BINDGEN=str(cache / "no-generator"), XDG_CACHE_HOME=str(cache),
                               LOCALAPPDATA=str(cache))
            environment.pop("JACKET_RECIPES", None)
            for name in names():
                for program in programs(name):
                    shutil.copy2(program, project / "main.jai")
                    said = run([jacket, "dep", "sync"], cwd=project, env=environment)
                    if "shipped" not in said:
                        raise Failed(f"{program.name}: `jacket dep sync` did not use the shipped library:\n{said}")
                    for arguments in (("run", "main.jai"), ("run", "-interp", "main.jai")):
                        output = run([jacket, *arguments], cwd=project, env=environment)
                        if "ok" not in output.split():
                            raise Failed(f"{program.name}: `jacket {' '.join(arguments)}` printed:\n{output}")
                lines.append(f"- {name}: the shipped version ran")
                print(lines[-1], flush=True)
    finally:
        shutil.rmtree(filled, ignore_errors=True)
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
    parser.add_argument("recipe", nargs="?")
    parser.add_argument("version", nargs="?")
    parser.add_argument("--new", action="store_true", help="test each upstream's newest release the recipe lacks")
    parser.add_argument("--fill", metavar="DIR", type=Path, help="build every default version into DIR")
    parser.add_argument("--filled", action="store_true", help="test a filled installation without a generator")
    parser.add_argument("--jacket", type=Path, help="the jacket to test with; jaic is taken from beside it")
    parser.add_argument("--select", metavar="REF",
                        help="only print, as JSON, the recipes that the changes since the commit REF can break")
    args = parser.parse_args()
    if args.select:
        changed = run(["git", "-C", ROOT, "diff", "--name-only", args.select, "HEAD"]).splitlines()
        print(json.dumps(affected(changed, names())))
        return 0
    jacket = (args.jacket or cargo_binary("jacket")).resolve()
    if args.fill:
        fill(jacket, args.fill)
        return 0
    if args.filled:
        try:
            report(["## Shipped libraries", "", *test_filled(jacket)])
        except (Failed, subprocess.TimeoutExpired) as error:
            print(error, file=sys.stderr)
            return 1
        return 0
    if args.new == bool(args.recipe):
        parser.error("name a recipe, or pass --new")

    lines, failed, work = ["## Library recipes", ""], False, []
    if args.new:
        for name in names():
            recipe = load(name)
            try:
                version = newest_release(recipe)
            except (LookupError, OSError, subprocess.TimeoutExpired) as error:
                lines.append(f"- {name}: upstream not read: {error}")
                continue
            if version in recipe.versions:
                lines.append(f"- {name}: {version} is the newest release and is listed")
            else:
                work.append((name, version))
    else:
        versions = [args.version] if args.version else load(args.recipe).versions
        work = [(args.recipe, version) for version in versions]

    if work:
        environment = dict(os.environ, JACKET_RECIPES=str(RECIPES))
        if "JACKET_BINDGEN" not in environment:
            environment["JACKET_BINDGEN"] = str(build_generator.build(jacket.parent / exe_name("jaic"), GENERATOR))
        for name, version in work:
            try:
                digest = test_version(jacket, environment, name, version)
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
