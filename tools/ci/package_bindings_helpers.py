#!/usr/bin/env python3
"""Put the native helpers Bindings_Generator needs into a release archive's native-libs/<platform>.

    python3 tools/ci/package_bindings_helpers.py --platform linux-x64 --llvm-prefix DIR --out DIR

- `libgenerator_platform`, shared (for `jaic -interp`) and static (for built programs), on every platform: library loading, symbol lookup and environment access
  for `generate_bindings` (stdlib/internal/developer-tools/generator-platform.jai).
- `libclang` (Linux and Windows, where it comes with its import library): from the same pinned LLVM release as the compiler, with the
  libraries it links beside it. macOS ships none: the Xcode toolchain every `generate_bindings` run
  already needs for the SDK's headers holds one, and jaic searches it (docs/maintainers/tools/releases.md,
  "Bindings_Generator"). Prints what was added and its size.
"""

import argparse
import shutil
import subprocess
from pathlib import Path

import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from developer_checks import build_generator_platform
from native_libs.build_native_libs import static_name
from toolkit.repo import ROOT


def build_static(prefix: Path, platform: str, out: Path) -> Path:
    """The helper as a static archive, which a built program (`jaic build.jai`) links like the other native libraries."""
    source = ROOT / "stdlib/internal/developer-tools/generator-platform-native.c"
    obj = out / "generator_platform.o"
    # Windows objects are position independent already, and clang rejects -fPIC for MSVC targets.
    pic = [] if platform.startswith("windows") else ["-fPIC"]
    subprocess.run(
        [build_generator_platform.sdk_tool(prefix, "clang", "clang"), "-std=c11", "-O2", *pic, "-c", str(source), "-o", str(obj)],
        check=True,
    )
    archive = out / static_name("generator_platform", platform)
    archive.unlink(missing_ok=True)
    subprocess.run([build_generator_platform.sdk_tool(prefix, "llvm-ar", "ar"), "rcs", str(archive), str(obj)], check=True)
    obj.unlink()
    return archive


def needed(library: Path) -> list[str]:
    """The shared libraries an ELF image names (DT_NEEDED)."""
    text = subprocess.run(
        ["readelf", "-d", str(library)], check=True, capture_output=True, text=True, encoding="utf-8"
    ).stdout
    return [
        line.split("[", 1)[1].split("]", 1)[0]
        for line in text.splitlines()
        if "(NEEDED)" in line
    ]


def copy_linux_libclang(prefix: Path, out: Path) -> list[Path]:
    """libclang.so and the LLVM libraries beside it in the release, found through $ORIGIN."""
    source = (prefix / "lib/libclang.so").resolve(strict=True)
    copied = [out / "libclang.so"]
    shutil.copy2(source, copied[0])
    pending = needed(source)
    seen = set()
    while pending:
        name = pending.pop()
        if name in seen:
            continue
        seen.add(name)
        found = prefix / "lib" / name
        if not found.exists():
            continue  # the system's (libc, libstdc++, libm...)
        target = out / name
        shutil.copy2(found.resolve(), target)
        copied.append(target)
        pending += needed(target)
    for image in copied:
        # The release's own run path points into its install tree.
        subprocess.run(["patchelf", "--set-rpath", "$ORIGIN", str(image)], check=True)
    return copied


def copy_windows_libclang(prefix: Path, out: Path) -> list[Path]:
    """libclang.dll for `jaic -interp` and its import library, which a built program links."""
    copied = []
    for name in ("bin/libclang.dll", "lib/libclang.lib"):
        source = prefix / name
        if not source.is_file():
            raise SystemExit(f"{prefix} has no {name}")
        shutil.copy2(source, out / source.name)
        copied.append(out / source.name)
    return copied


def main() -> None:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("--platform", required=True)
    parser.add_argument("--llvm-prefix", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    added = [
        build_generator_platform.build(args.llvm_prefix, args.out, record_nm=False),
        build_static(args.llvm_prefix, args.platform, args.out),
    ]
    if args.platform.startswith("linux"):
        added += copy_linux_libclang(args.llvm_prefix, args.out)
    elif args.platform.startswith("windows"):
        added += copy_windows_libclang(args.llvm_prefix, args.out)
    total = 0
    for path in added:
        size = path.stat().st_size
        total += size
        print(f"{path.name}: {size / 1024:.0f} KiB")
    print(f"Bindings_Generator helpers for {args.platform}: {total / 1048576:.2f} MiB")


if __name__ == "__main__":
    main()
