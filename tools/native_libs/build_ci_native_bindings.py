#!/usr/bin/env python3
"""Real pinned C provider closure for CI; no Jai implementation or staging overlay."""

import argparse
import ctypes
import json
import os
from pathlib import Path
import platform
import shlex
import subprocess
import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from binding_providers.build_dependencies import INPUTS
from binding_providers.rpmalloc_profiles import PROFILES, c_definitions
from binding_providers.build_rpmalloc import platform_c_flags
from toolkit.hashing import sha256_file
from toolkit.host import require_tool
from toolkit.repo import ROOT
from toolkit.upstream import Manifest


def selected_libraries():
    manifest = json.loads(
        (ROOT / "tools/binding_providers/ci-rpmalloc-profiles.json").read_text(encoding="utf-8")
    )
    profiles = {p["sdk"]: p for p in PROFILES}
    names = manifest["sdk_profiles"]
    if not names or len(names) != len(set(names)) or set(names) - profiles.keys():
        raise ValueError(
            "CI profile inventory is duplicated or absent from production profiles"
        )
    selected = {name for name in INPUTS if not name.startswith("binding_rpmalloc_")}
    if platform.system() != "Darwin":
        selected.difference_update({"fsevents_context_probe"})
    for name in names:
        selected.update([name, profiles[name]["callbacks"]])
    return sorted(selected), [profiles[name] for name in names], manifest["native_abi"]


# Probes this script builds that are not libraries of `build_dependencies.py`: the ABI probe against FreeType and the
# vendored sources, and the rpmalloc counter probes against the profile libraries.
ABI_PROBE = "abi_probe"
ABI_PROBE_LIBRARIES = {"lz4", "xxhash070", "meshoptimizer", "mojoshader"}
COUNTER_PROBES = {"rpmalloc_live_config_probe", "rpmalloc_adaptive_probe"}


def provided_names():
    """Every name a test can link that this script builds (what `--library` accepts)."""
    libraries, _, _ = selected_libraries()
    return {*libraries, ABI_PROBE, *COUNTER_PROBES}


def select(requested, libraries, profiles):
    """What to build for the probes `requested` (all when none): (libraries, profiles, whether the ABI probe, whether
    the counter probes).

    A probe brings the libraries it is built from (the ABI probe the vendored sources it includes, the counter probes
    the rpmalloc profiles), and nothing else, so the pinned archives of the others are never fetched.

        >>> select(["stb_image"], ["lz4", "stb_image"], [])
        (['stb_image'], [], False, False)
        >>> select(["abi_probe"], ["lz4", "xxhash070", "meshoptimizer", "mojoshader", "imgui"], [])[0]
        ['lz4', 'meshoptimizer', 'mojoshader', 'xxhash070']
    """
    if not requested:
        return libraries, profiles, True, True
    asked = set(requested)
    unknown = asked - set(libraries) - {ABI_PROBE} - COUNTER_PROBES
    if unknown:
        raise ValueError("not provided by this script: " + ", ".join(sorted(unknown)))
    chosen = asked & set(libraries)
    abi = ABI_PROBE in asked
    counters = bool(asked & COUNTER_PROBES)
    if abi:
        chosen |= ABI_PROBE_LIBRARIES
    if counters:
        chosen |= {name for p in profiles for name in (p["sdk"], p["callbacks"])}
    used = [p for p in profiles if p["sdk"] in chosen or p["callbacks"] in chosen]
    return sorted(chosen), used, abi, counters


def build_counter_probes(output, profiles):
    """The same real SDK/C counter fixtures as the accepted native baseline."""
    api = json.loads(
        (ROOT / "stdlib/internal/bindings/rpmalloc-sdk/provenance.json").read_text(encoding="utf-8")
    )
    prepared = output / "rpmalloc-source"
    cc = os.environ.get("CC", "cc")
    common = [
        *platform_c_flags(platform.system()),
        "-std=c11",
        "-fPIC",
        "-pthread",
        "-Wall",
        "-Wextra",
        "-Werror",
        "-isystem",
        str(prepared),
    ]
    live = []
    for raw in [False, True]:
        profile = next(
            p
            for p in profiles
            if p["statistics"]
            and p["global_cache"]
            and p["thread_cache"]
            and p["assertions"]
            and p["validation"]
            and not p["adaptive"]
            and p["raw"] == raw
            and (not raw or not p["public_heaps"])
        )
        aliases = (
            [
                "-Dnative_error_mode=raw_native_error_mode",
                "-Dnative_error=raw_native_error",
                "-Dnative_name=raw_native_name",
                "-Dnative_size=raw_native_size",
                "-DLIVE_NAME_COPY=" + profile["facade_prefix"] + "name_copy",
            ]
            if raw
            else []
        )
        obj = output / ("ci-live-raw.o" if raw else "ci-live.o")
        subprocess.run(
            [
                cc,
                *common,
                *c_definitions(profile, api["functions"]),
                *aliases,
                "-c",
                str(ROOT / "stdlib/Bindings_Generator/tests/driven/sdk/rpmalloc_live_config_probe.c"),
                "-o",
                str(obj),
            ],
            check=True,
        )
        live.append(obj)
    adaptive = next(
        p
        for p in profiles
        if p["adaptive"]
        and not p["raw"]
        and p["global_cache"]
        and p["thread_cache"]
        and p["assertions"]
        and p["validation"]
    )
    flags = [
        "-D" + name + "=" + str(value) for name, value in adaptive["options"].items()
    ]
    flags += [
        "-D" + f["name"] + "=binding_adaptive_probe_" + f["name"]
        for f in api["functions"]
    ]
    obj = output / "ci-adaptive.o"
    subprocess.run(
        [
            cc,
            *common,
            "-O2",
            *flags,
            "-c",
            str(ROOT / "stdlib/Bindings_Generator/tests/driven/sdk/rpmalloc_adaptive_probe.c"),
            "-o",
            str(obj),
        ],
        check=True,
    )
    suffix = "dylib" if platform.system() == "Darwin" else "so"
    shared = (
        ["-dynamiclib", "-Wl,-rpath,@loader_path"]
        if suffix == "dylib"
        else ["-shared", "-Wl,-rpath,$ORIGIN"]
    )
    for name, objects, dependencies in [
        (
            "rpmalloc_live_config_probe",
            live,
            [
                "-L",
                str(output),
                "-lbinding_rpmalloc_sdk",
                "-lbinding_rpmalloc_sdk_raw_base",
            ],
        ),
        ("rpmalloc_adaptive_probe", [obj], []),
    ]:
        subprocess.run(
            ["ar", "rcs", str(output / ("lib" + name + ".a")), *map(str, objects)],
            check=True,
        )
        subprocess.run(
            [
                cc,
                *shared,
                "-pthread",
                *map(str, objects),
                *dependencies,
                "-lm",
                "-o",
                str(output / ("lib" + name + "." + suffix)),
            ],
            check=True,
        )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument(
        "--library",
        action="append",
        help="build only this probe and what it is built from (repeat for several); every probe when none",
    )
    args = parser.parse_args()
    if platform.system() not in {"Darwin", "Linux"}:
        parser.error("this real SDK provider recipe requires a macOS/Linux build host")
    output = args.output.resolve()
    if output.exists():
        parser.error(
            "native provider output must be fresh; preserve prior receipts and choose a new path"
        )
    if output.is_relative_to((ROOT / "stdlib").resolve()):
        parser.error(
            "test provider output must remain outside production library sources"
        )
    all_libraries, all_profiles, abi = selected_libraries()
    try:
        libraries, profiles, with_abi_probe, with_counters = select(args.library, all_libraries, all_profiles)
    except ValueError as error:
        parser.error(str(error))
    if with_abi_probe:
        # The ABI probe compiles against FreeType; check before building anything.
        pkg_config = require_tool(
            "pkg-config",
            "install pkg-config and FreeType (`brew install pkg-config freetype`, or `apt install pkg-config libfreetype-dev`)",
        )
    input_files = [
        Path(__file__).resolve(),
        ROOT / "tools/binding_providers/ci-rpmalloc-profiles.json",
        ROOT / "tools/binding_providers/build_dependencies.py",
        ROOT / "tools/binding_providers/build_rpmalloc.py",
        ROOT / "tools/binding_providers/prepare_rpmalloc.py",
        ROOT / "tools/binding_providers/rpmalloc_profiles.py",
        ROOT / "tools/binding_providers/config.py",
        ROOT / "stdlib/Bindings_Generator/tests/driven/sdk/abi_probe.c",
        ROOT / "stdlib/Bindings_Generator/tests/driven/sdk/rpmalloc_live_config_probe.c",
        ROOT / "stdlib/Bindings_Generator/tests/driven/sdk/rpmalloc_adaptive_probe.c",
    ]
    # Guard the independent native producer closure, not only its Python recipe.
    # Official SDK implementation identity remains checked by the preparer/pins.
    input_files += [
        ROOT / "tools/bindings/sources.json",
        ROOT / "tools/binding_providers/sdl_sdk_headers.py",
        ROOT / "stdlib/internal/bindings/rpmalloc-sdk/provenance.json",
        ROOT / "stdlib/internal/bindings/rpmalloc-callbacks/bridge.c",
        ROOT / "stdlib/internal/bindings/callback-context/bridge.c",
    ]
    for suffix in ("*.c", "*.h", "*.inc", "*.patch"):
        input_files += sorted(
            (ROOT / "stdlib/internal/bindings/rpmalloc-heaps").glob(suffix)
        )
    source_hashes = {
        str(p.relative_to(ROOT)): sha256_file(p)
        for p in input_files
    }
    command = [
        sys.executable,
        str(ROOT / "tools/binding_providers/build_dependencies.py"),
        "--output",
        str(output),
    ]
    for name in libraries:
        command += ["--library", name]
    if libraries:
        subprocess.run(command, check=True)
    if with_counters:
        build_counter_probes(output, all_profiles)
    suffix = "dylib" if platform.system() == "Darwin" else "so"
    compile_command = None
    if with_abi_probe:
        vendor = ROOT / ".work/vendor"
        pins = Manifest()
        includes = [
            vendor / "lz4/lib",
            vendor / "xxhash070",
            vendor / "meshoptimizer/src",
            vendor / pins.pin("mojoshader")["archive"]["root"],
        ]
        font_flags = shlex.split(
            subprocess.check_output([pkg_config, "--cflags", "freetype2"], text=True, encoding="utf-8")
        )
        flags = ["-dynamiclib"] if platform.system() == "Darwin" else ["-shared", "-fPIC"]
        probe = output / ("libabi_probe." + suffix)
        compile_command = ["cc", "-Wall", "-Wextra", "-Werror", *flags, *font_flags]
        for include in includes:
            compile_command += ["-isystem", str(include)]
        compile_command += [
            str(ROOT / "stdlib/Bindings_Generator/tests/driven/sdk/abi_probe.c"),
            "-o",
            str(probe),
        ]
        subprocess.run(compile_command, check=True)
        # The compiler links a named `#library` from the static `lib<name>.a` in the native
        # directories, so the probe is also published as an archive.
        probe_object = output / "abi_probe.o"
        static_command = [
            "cc",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-fPIC",
            "-c",
            *font_flags,
        ]
        for include in includes:
            static_command += ["-isystem", str(include)]
        static_command += [str(ROOT / "stdlib/Bindings_Generator/tests/driven/sdk/abi_probe.c"), "-o", str(probe_object)]
        subprocess.run(static_command, check=True)
        subprocess.run(["ar", "rcs", str(output / "libabi_probe.a"), str(probe_object)], check=True)
    queries = []
    keys = [
        "statistics",
        "raw",
        "public_heaps",
        "global_cache",
        "thread_cache",
        "assertions",
        "validation",
        "adaptive",
    ]
    for profile in profiles:
        library = output / ("lib" + profile["sdk"] + "." + suffix)
        loaded = ctypes.CDLL(str(library))
        query = getattr(loaded, profile["facade_prefix"] + "build_flags")
        query.restype = ctypes.c_uint32
        query.argtypes = []
        value = query()
        expected = (abi << 16) | sum(
            int(bool(profile[key])) << i for i, key in enumerate(keys)
        )
        if value != expected:
            raise RuntimeError(
                f"Native profile ABI/flags mismatch: {library}: {value} != {expected}"
            )
        queries.append({"profile": profile["sdk"], "actual_flags": value})
    hashes = {
        p.name: sha256_file(p)
        for p in output.iterdir()
        if p.is_file()
        and not p.name.startswith("._")
        and p.suffix in {".a", ".so", ".dylib"}
    }
    if source_hashes != {
        str(p.relative_to(ROOT)): sha256_file(p)
        for p in input_files
    }:
        raise RuntimeError("native provider source inputs changed during construction")
    (output / "ci-provider-receipt.json").write_text(
        json.dumps(
            {
                "libraries_requested": libraries,
                "profiles": queries,
                "native_abi": abi,
                "source_inputs": source_hashes,
                "assets": hashes,
                "abi_probe_command": compile_command,
                "qualification": "Actual native ABI flag queries only; not allocator lifecycle, full SDK, sanitizer or platform runtime proof",
            },
            indent=2,
        )
        + "\n", encoding="utf-8"
    )


if __name__ == "__main__":
    main()
