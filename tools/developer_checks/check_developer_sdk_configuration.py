#!/usr/bin/env python3
"""Verify production helper/foreign links and discovery through a configured SDK."""
import json
from pathlib import Path
import platform
import re
import shutil
import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from developer_checks import build_developer_bindings
from toolkit import llvm
from developer_checks.dev_common import ENV, JAIFMT, ROOT, labeled_runner, sha256_file, cargo_binary, output_dir
from developer_checks.build_developer_bindings import llvm_prefix


run = labeled_runner("Configured SDK check", expected=None, stdout=True, timeout=60)


def link(path, target):
    if path.is_symlink():
        path.unlink()
    elif path.exists():
        raise RuntimeError(f"Refusing to replace non-symlink SDK fixture path: {path}")
    path.symlink_to(target, target_is_directory=target.is_dir())


def dependencies(binary, sdk_library):
    if platform.system() == "Darwin":
        output = run(["/usr/bin/otool", "-L", binary])
        paths = [line.strip().split(" (compatibility", 1)[0] for line in output.splitlines()[1:]]
    else:
        output = run(["ldd", binary])
        paths = re.findall(r"=>\s+(\S+)", output)
    selected = [path for path in paths if "libclang" in Path(path).name]
    if platform.system() == "Darwin":
        # The spelling follows the SDK: `libclang.dylib`, or a versioned name such as
        # `libclang.13.dylib` from a conda SDK.
        valid = len(selected) == 1 and re.fullmatch(r"@(rpath|loader_path)/libclang(\.[0-9.]+)?\.dylib", selected[0])
    else:
        valid = selected and all(Path(path).resolve() == sdk_library.resolve() for path in selected)
    if not valid:
        raise RuntimeError(f"Production executable does not select the configured/bundled libclang runtime: {selected}")
    return selected


def main():
    host = platform.system()
    if host not in {"Darwin", "Linux"}:
        raise RuntimeError("Configured SDK execution check currently requires macOS/Linux")
    primary = llvm_prefix().resolve()
    sdk = output_dir("developer-tools-configured-sdk")
    if sdk.is_symlink():
        raise RuntimeError("Configured SDK fixture root must be an owned directory")
    # The builder resolves its prefix. Use that same directory identity when a
    # parent build directory is symlinked (for example to an external volume).
    sdk = sdk.resolve()
    (sdk / "bin").mkdir(parents=True, exist_ok=True)
    link(sdk / "include", primary / "include")
    link(sdk / "lib", primary / "lib")
    wrapper = sdk / "bin/clang"
    if wrapper.is_symlink():
        raise RuntimeError("Configured compiler wrapper must be an owned file")
    shutil.copyfile(ROOT / "stdlib/Bindings_Generator/tests/driven/configured-clang.py", wrapper)
    wrapper.chmod(0o755)
    marker = sdk / "include-probe.txt"
    (sdk / "compiler.json").write_text(json.dumps({"compiler": str(primary / "bin/clang"), "include_probe_marker": str(marker)}) + "\n", encoding="utf-8")
    library_name = "libclang.dylib" if host == "Darwin" else "libclang.so"
    sdk_library = sdk / "lib" / library_name
    evidence = {"scope": "production source-built helper, include discovery and public native consumers through a nondefault owned SDK layout",
                "configured_prefix": str(sdk), "underlying_official_sdk": str(primary), "consumers": []}
    try:
        helper = build_developer_bindings.build(sdk)
        native_directory = ROOT / "stdlib/internal/developer-tools/clang-bindings"
        library = native_directory / library_name
        if host == "Darwin":
            manifest = json.loads((native_directory / "runtime-sdk.json").read_text(encoding="utf-8"))
            sdk_digest = sha256_file(sdk_library)
            bundled = [entry for name, entry in manifest.items() if name.startswith("libclang")]
            if library.is_symlink() or not any(entry["sdk_sha256"] == sdk_digest for entry in bundled):
                raise RuntimeError("Production bundled libclang did not originate from the configured SDK")
            evidence["bundled_runtime"] = manifest
        elif library.readlink() != sdk_library:
            raise RuntimeError("Production native facade link did not retain configured SDK path")
        evidence["helper_libclang"] = dependencies(helper, sdk_library)
        if host == "Darwin":
            load_commands = run(["/usr/bin/otool", "-l", helper])
            rpaths = re.findall(r"cmd LC_RPATH\n\s+cmdsize \d+\n\s+path (.*?) \(offset", load_commands)
        else:
            dynamic = run(["readelf", "-d", helper])
            rpaths = [part for value in re.findall(r"\((?:RPATH|RUNPATH)\).*?\[(.*?)\]", dynamic) for part in value.split(":")]
        if host != "Darwin" and str(sdk / "lib") not in rpaths:
            raise RuntimeError("Production helper lacks the configured runtime library search path")
        # A conda compiler adds an rpath to its own library directory to everything it links; it
        # is harmless while every runtime dependency is loader-relative, which takes precedence.
        if host == "Darwin" and rpaths and not all(path.startswith("@loader_path/") for path in evidence["helper_libclang"]):
            raise RuntimeError("Mac helper must load its bundled runtime directly, without SDK rpaths")
        evidence["helper_runtime_search_paths"] = rpaths
        extension = "dylib" if host == "Darwin" else "so"
        flags = ["-dynamiclib"] if host == "Darwin" else ["-shared", "-fPIC"]
        run([sdk / "bin/clang", "-std=c11", "-Wall", "-Wextra", "-Werror", *flags,
             ROOT / "stdlib/Bindings_Generator/tests/driven/bindings-configured-sdk.c", "-o", output_dir(f"libdeveloper_tools_configured.{extension}")])
        jaic = cargo_binary("jaic")
        # The generator's loader takes the libclang of the install named.
        configured = {name: value for name, value in ENV.items() if name != llvm.sys_prefix_var()}
        configured["LLVM_PREFIX"] = str(sdk)
        # The libclang the generator loads is the configured SDK's, whose major and minor version the pins name.
        run([jaic, ROOT / "stdlib/Bindings_Generator/tests/driven/bindings-configured-sdk-version.jai", "-interp", "--", llvm.major_minor()], expected="ok\n", env=configured)
        for mode in ["interp", "o0", "o2"]:
            if marker.exists():
                marker.unlink()
            emitter = output_dir(f"developer-tools-configured-emitter-{mode}")
            fixture = ROOT / "stdlib/Bindings_Generator/tests/driven/bindings-configured-sdk.jai"
            if mode == "interp":
                run([jaic, fixture, "-interp"], expected="ok\n", env=configured)
            else:
                run([jaic, fixture, f"-O{mode[1:]}", "-exe", emitter], env=configured)
                run([emitter], expected="ok\n", env=configured)
                loaded = run(["/usr/bin/otool", "-L", emitter] if host == "Darwin" else ["ldd", emitter])
                if "libclang" in loaded:
                    raise RuntimeError(f"A generator program must load libclang when it runs, not link it:\n{loaded}")
            if not marker.is_file():
                raise RuntimeError("Production include discovery did not invoke the configured SDK compiler")
            roundtrip = ROOT / "stdlib/Bindings_Generator/tests/driven/bindings-configured-sdk-roundtrip.jai"
            consumer = output_dir(f"developer-tools-configured-roundtrip-{mode}")
            if mode == "interp":
                run([jaic, roundtrip, "-interp", "-I", output_dir()], expected="ok\n")
            else:
                run([jaic, roundtrip, f"-O{mode[1:]}", "-I", output_dir(), "-exe", consumer])
                run([consumer], expected="ok\n")
        generated = output_dir("developer-tools-configured-generated.jai")
        run([JAIFMT, "--config", ROOT / "jacket.toml", generated])
        run([JAIFMT, "--config", ROOT / "jacket.toml", "--check", generated])
        run([cargo_binary("jailint"), "-D", "warnings", "-I", output_dir(), generated])
        (output_dir("developer-tools-configured-sdk-evidence.json")).write_text(json.dumps(evidence, indent=2) + "\n", encoding="utf-8")
    finally:
        build_developer_bindings.build(primary)
    print("Configured SDK production helper/links/discovery and two public interpreter/native O0/O2 fixtures passed")
    return 2


if __name__ == "__main__":
    main()
