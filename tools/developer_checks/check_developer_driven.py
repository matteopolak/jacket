#!/usr/bin/env python3
"""Every program in `stdlib/**/tests/driven/` that no other check names, found and run by one rule.

A driven program is a `main` that a tool builds with its own flags, inputs or native libraries. The checks
of this directory name the ones they run. This check finds the rest on its own, so a program added to a
`tests/driven` folder is run without being listed anywhere:

- a program runs interpreted with `-I <work>` and succeeds when it exits 0;
- one that asserts `args.count == 2` gets a private output directory, and one that asserts `args.count == 3`
  also gets the shared library built from its `<name>-native.c` or `<name>-native.cpp` neighbour;
- a program that imports a generated module (`#import "<name>-generated"`) runs after the program that writes
  that module, which is found by the module name appearing in its source.

`NOT_RUN` lists, with a reason each, the programs this host cannot run. `test_developer_tools.py` fails when a
listed program is missing, would not be found here, or has no reason.

    python3 tools/developer_checks/check_developer_driven.py [name ...]
"""
import os
import re
import shutil
import sys

from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from developer_checks import build_developer_bindings, build_generator_platform
from developer_checks.dev_common import ENV, JAIC, labeled_runner
from developer_checks.driven_sources import GENERATED_MODULE, driven_matching, entry_points, named_by_tools
from repo_output import output_dir

# The files that name programs without running them: this check and the ones that read its tables.
OWN_FILES = {"check_developer_driven.py", "test_developer_tools.py", "driven_sources.py"}

SDK_REASON = (
    "built against the pinned third-party libraries and platform probes that tools/binding_providers/"
    "build_dependencies.py compiles from downloaded sources for the target platform"
)

# Programs this host cannot run: a pattern over the name relative to its `tests/driven` folder, and the reason.
NOT_RUN = [
    (r"^sdk/", SDK_REASON),
    (
        r"^(bindings-canonical-(bridge|driver|libraries)|bindings-public-cpp-bridge|generator-opaque-printer|"
        r"generator-platform-logical(-output)?|debug-(break-once|final-contract)|generator-runtime-ci-loader)\.jai$",
        "load a native library whose build line or location only the program's own notes describe",
    ),
    (
        r"(-roundtrip|-consumer|-target)\.jai$|^(bindings-macro-mixed-values|generator-model-(construction|literals|templates))\.jai$",
        "read a module or library that another program writes, with arguments this check does not derive",
    ),
]

# Programs that stop on an assertion of the library on purpose, and the message they must stop with.
ABORTS = {
    "generator-emission-negative-indent.jai": "Bindings_Generator: negative indentation depth",
    "generator-emission-no-options.jai": "Bindings_Generator: spacing requires active options",
}

ARGUMENTS = re.compile(r"assert\(\s*(?:args|arguments)\.count\s*==\s*(\d+)")
COMMAND_TIMEOUT = 120


def reason_not_run(name):
    """Why this host does not run the program `name`, or None."""
    for pattern, reason in NOT_RUN:
        if re.search(pattern, name):
            return reason
    return None


def native_library(name, work):
    """Build the `<program>-native.c` or `<program>-native.cpp` beside the program into `work` and return the
    library, or None when it has none. The library is named as the program writes it into the module it
    generates: the program name without `bindings-`, with underscores."""
    stem = name.removesuffix(".jai").rsplit("/", 1)[-1]
    prefix = build_developer_bindings.llvm_prefix()

    for suffix, compiler, standard in [("c", "clang", "-std=c11"), ("cpp", "clang++", "-std=c++17")]:
        sources = driven_matching(f"{stem}-native.{suffix}")

        if sources:
            library = build_developer_bindings.shared_library(stem.removeprefix("bindings-").replace("-", "_"), work)
            run([prefix / "bin" / compiler, standard, "-Wall", "-Wextra", "-Werror",
                 *build_developer_bindings.shared_flags(), sources[0], "-o", library])
            return library

    return None


run = labeled_runner("Driven programs", expected=None, timeout=COMMAND_TIMEOUT)


def program_arguments(path, work, library):
    """The arguments the program asks for, or None when it asks for something this check cannot supply."""
    asked = {int(count) for count in ARGUMENTS.findall(path.read_text(encoding="utf-8"))}
    if not asked or asked == {1}:
        return []
    if asked == {2}:
        return [work]
    if asked == {3}:
        return [work, library] if library else None
    return None


def writer_of(module, entries):
    """The program whose source names the generated module, other than the ones that import it."""
    writers = [
        name
        for name, path in entries.items()
        if f"{module}.jai" in path.read_text(encoding="utf-8") and module not in GENERATED_MODULE.findall(path.read_text(encoding="utf-8"))
    ]
    return writers[0] if len(writers) == 1 else None


EXPORT_FILE = re.compile(r"profiler-[\w-]+\.codex")


def exports_read(source):
    """The `.codex` files the program names but does not write: a program that passes `-export_file` writes its own."""
    return [] if "-export_file" in source else sorted(set(EXPORT_FILE.findall(source)))


def exporter_of(exported, entries):
    """The one program that writes the `.codex` file `exported` with the Codex plugin's `-export_file`."""
    writers = [name for name, path in entries.items() if exported in path.read_text(encoding="utf-8") and "-export_file" in path.read_text(encoding="utf-8")]
    return writers[0] if len(writers) == 1 else None


def plan(entries, claimed):
    """The programs to run in order, each as (name, writer or None): the unclaimed programs, a writer first
    when one imports what it writes."""
    ordered, seen = [], set()
    for name, path in entries.items():
        if name in claimed or name in seen:
            continue
        modules = GENERATED_MODULE.findall(path.read_text(encoding="utf-8"))
        for exported in exports_read(path.read_text(encoding="utf-8")):
            writer = exporter_of(exported, entries)
            if writer and writer not in seen:
                ordered.append((writer, None))
                seen.add(writer)
        for module in modules:
            writer = writer_of(module, entries)
            if writer and writer not in seen:
                ordered.append((writer, None))
                seen.add(writer)
        ordered.append((name, modules))
        seen.add(name)
    return ordered


def unclaimed_programs():
    """Every entry point no tool names, by name."""
    entries = entry_points()
    return entries, named_by_tools(excluding=OWN_FILES)


def main(only=()):
    entries, claimed = unclaimed_programs()
    work = output_dir("driven-programs")
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)
    libraries = work / "libraries"
    libraries.mkdir()
    build_generator_platform.build(output_dir=libraries)
    environment = dict(ENV, JAIC_NATIVE_LIBS=os.pathsep.join(filter(None, [str(work), str(libraries), ENV.get("JAIC_NATIVE_LIBS")])))
    failures, ran, skipped = [], 0, []

    for name, modules in plan(entries, claimed):
        if only and not any(part in name for part in only):
            continue
        reason = reason_not_run(name)
        if reason:
            skipped.append(name)
            continue
        path = entries[name]
        try:
            library = native_library(name, work)
        except RuntimeError as error:
            failures.append(str(error))
            continue
        arguments = program_arguments(path, work, library)
        if arguments is None:
            failures.append(f"{name}: asks for arguments this check cannot supply")
            continue
        command = [JAIC, path, "-interp", "-no_workspace_output", "-I", work, *(["--", *arguments] if arguments else [])]
        try:
            if name in ABORTS:
                result = run(command, env=environment, code=1, stderr=None)
                if ABORTS[name] not in result.stderr:
                    raise RuntimeError(f"{name}: did not stop with `{ABORTS[name]}`")
            else:
                run(command, env=environment)
            ran += 1
        except RuntimeError as error:
            failures.append(str(error))

    if failures:
        raise RuntimeError(f"{len(failures)} driven programs failed:\n" + "\n".join(failures))
    print(f"{ran} driven programs ran; {len(skipped)} are not run on this host")


if __name__ == "__main__":
    main(sys.argv[1:])
