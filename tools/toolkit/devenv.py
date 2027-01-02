"""The environment a build of the compiler from a checkout needs, worked out in this one place.

`tools/dev/dev.py` and the git hooks call `apply()` before they run cargo, so a person sets no variables:

- `LLVM_SYS_<major><minor>_PREFIX` and `LLVM_PREFIX`: the LLVM `just setup` prepared on Windows, Homebrew's
  `llvm@<major>` on macOS, the distribution's on Linux.
- On Windows with MSVC: `--target` through `CARGO_BUILD_TARGET`, the static C runtime in the target's
  rustflags, and on `PATH` the LLVM tools (`clang`, `llvm-lib`, `wasm-ld`) and the standard library's DLLs.

A variable the person set is kept.
"""

from __future__ import annotations

import os
import shutil
import subprocess
from collections.abc import Mapping, MutableMapping
from pathlib import Path

from toolkit import llvm, llvm_release
from toolkit.host import host_cpu, host_os
from toolkit.repo import ROOT

__all__ = ["apply", "changes", "llvm_prefix", "rust_host"]

CRT_STATIC = "-C target-feature=+crt-static"
DLL_FOLDERS = ("stdlib/internal/runtime/crash-native", "stdlib/Debug/debug-native")


def rust_host() -> str | None:
    """The target triple cargo builds for by default (`rustc -vV`), or None without a Rust toolchain. Asked of
    rustc, not of Python: an x64 Python on Windows arm64 reports an x64 machine."""
    try:
        out = subprocess.run(["rustc", "-vV"], cwd=ROOT, capture_output=True, text=True, check=True, encoding="utf-8")
    except (OSError, subprocess.SubprocessError):
        return None
    return next((line.removeprefix("host: ") for line in out.stdout.splitlines() if line.startswith("host: ")), None)


def _version(config: str | Path) -> str:
    try:
        return subprocess.run([str(config), "--version"], capture_output=True, text=True, check=True,
                              encoding="utf-8").stdout.strip()
    except (OSError, subprocess.SubprocessError):
        return ""


def _installed(system: str) -> Path | None:
    """The pinned LLVM version where macOS and Linux package managers put it."""
    major = llvm.major()
    if system == "macos":
        places = [Path(root) / f"llvm@{major}" for root in ("/opt/homebrew/opt", "/usr/local/opt")]
        if shutil.which("brew"):
            done = subprocess.run(["brew", "--prefix", f"llvm@{major}"], capture_output=True, text=True,
                                  encoding="utf-8")
            if done.returncode == 0:
                places.insert(0, Path(done.stdout.strip()))
    else:
        places = [Path(f"/usr/lib/llvm-{major}")]
    for place in places:
        if (place / "bin/llvm-config").is_file():
            return place
    for name in (f"llvm-config-{major}", "llvm-config"):
        config = shutil.which(name)
        if config and _version(config).startswith(llvm.major_minor() + "."):
            done = subprocess.run([config, "--prefix"], capture_output=True, text=True, encoding="utf-8")
            if done.returncode == 0:
                return Path(done.stdout.strip())
    return None


def llvm_prefix(environ: Mapping[str, str], system: str, cpu: str) -> Path | None:
    """The LLVM to build against: the one a variable names, else the pinned version's install. On Windows that is
    the cache folder `just setup` fills, named even when it is not there, so that no other LLVM is taken."""
    for name in (llvm.sys_prefix_var(), "LLVM_PREFIX"):
        if environ.get(name):
            return Path(environ[name])
    if system != "windows":
        return _installed(system)
    root = Path(environ["JACKET_CACHE_DIR"]) if environ.get("JACKET_CACHE_DIR") else None
    return llvm_release.cached_prefix(cpu, _pins(), root)


def _pins() -> dict:
    from ci import pins

    return pins.load()


def changes(environ: Mapping[str, str], system: str, triple: str | None, prefix: Path | None) -> dict[str, str]:
    """The variables to set on top of `environ` for a build on `system` (`triple` is rustc's host) with the LLVM
    at `prefix`."""
    new: dict[str, str] = {}
    if prefix is not None:
        for name in (llvm.sys_prefix_var(), "LLVM_PREFIX"):
            if not environ.get(name):
                new[name] = prefix.as_posix()
    if system != "windows":
        return new
    # The LLVM tools, and the DLLs `just build` puts beside the standard library, which programs load by name.
    folders = [str(prefix / "bin")] if prefix is not None and (prefix / "bin").is_dir() else []
    folders += [str(ROOT / folder) for folder in DLL_FOLDERS]
    path = environ.get("PATH", "").split(os.pathsep)
    absent = [folder for folder in folders if folder not in path]
    if absent:
        new["PATH"] = os.pathsep.join([*absent, *filter(None, [environ.get("PATH", "")])])
    target = environ.get("CARGO_BUILD_TARGET") or triple
    if not target or not target.endswith("-msvc"):
        return new
    if not environ.get("CARGO_BUILD_TARGET"):
        new["CARGO_BUILD_TARGET"] = target
    # RUSTFLAGS, when set, replaces the target's own variable.
    flags = "RUSTFLAGS" if environ.get("RUSTFLAGS") else f"CARGO_TARGET_{target.upper().replace('-', '_')}_RUSTFLAGS"
    for name in (flags, "RUSTDOCFLAGS"):
        if "crt-static" not in environ.get(name, ""):
            new[name] = " ".join(filter(None, [environ.get(name, ""), CRT_STATIC]))
    return new


def apply(environ: MutableMapping[str, str] = os.environ) -> None:
    """Sets what a build needs in `environ`, which the processes started after inherit."""
    system = host_os()
    triple = rust_host()
    cpu = {"x86_64": "x64", "aarch64": "arm64"}.get((triple or "").split("-")[0], host_cpu())
    environ.update(changes(environ, system, triple, llvm_prefix(environ, system, cpu)))
