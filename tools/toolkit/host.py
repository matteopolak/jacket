"""Facts about the machine a script runs on.

    host_os()          "macos" | "linux" | "windows"
    host_cpu()         "arm64" | "x64"
    exe_name(name)     `name` with `.exe` appended on Windows
    cache_dir()        the user's cache folder for what every checkout shares
    require_tool(name, hint)  the path of `name` on PATH, or exit saying how to install it
    brew_prefix()      Homebrew's prefix on macOS (`$HOMEBREW_PREFIX`, else `brew --prefix`), or None
"""

from __future__ import annotations

import functools
import os
import platform
import shutil
import subprocess
import sys
from pathlib import Path

__all__ = ["brew_prefix", "cache_dir", "exe_name", "host_cpu", "host_os", "require_tool"]

_SYSTEMS = {"darwin": "macos", "linux": "linux", "win32": "windows"}
_CPUS = {"arm64": "arm64", "aarch64": "arm64", "amd64": "x64", "x86_64": "x64", "x64": "x64"}


def host_os() -> str:
    """This machine's OS in the names the lint profiles and platform directories use."""
    return _SYSTEMS.get(sys.platform, sys.platform)


def host_cpu() -> str:
    """This machine's CPU in the names the lint profiles and platform directories use."""
    machine = platform.machine().lower()
    return _CPUS.get(machine, machine)


def exe_name(name: str, os_name: str | None = None) -> str:
    """`name` as an executable's file name on `os_name` (default: this machine)."""
    return name + ".exe" if (os_name or host_os()) == "windows" else name


def cache_dir() -> Path:
    """The user's cache folder for jacket, which every checkout and worktree shares: `JACKET_CACHE_DIR`, else
    `%LOCALAPPDATA%/jacket` on Windows, `~/Library/Caches/jacket` on macOS, `$XDG_CACHE_HOME/jacket` (`~/.cache/jacket`)
    elsewhere."""
    override = os.environ.get("JACKET_CACHE_DIR")
    if override:
        return Path(override)
    system = host_os()
    if system == "windows":
        base = os.environ.get("LOCALAPPDATA") or Path.home() / "AppData" / "Local"
    elif system == "macos":
        base = Path.home() / "Library" / "Caches"
    else:
        base = os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache"
    return Path(base) / "jacket"


@functools.cache
def brew_prefix() -> Path | None:
    """Homebrew's prefix on macOS (headers in `include/`, libraries in `lib/`); None elsewhere or without Homebrew."""
    if host_os() != "macos":
        return None
    if os.environ.get("HOMEBREW_PREFIX"):
        return Path(os.environ["HOMEBREW_PREFIX"])
    if shutil.which("brew"):
        try:
            out = subprocess.run(["brew", "--prefix"], capture_output=True, text=True, check=True, timeout=30, encoding="utf-8")
            return Path(out.stdout.strip())
        except (OSError, subprocess.SubprocessError):
            pass
    return None


def require_tool(name: str, hint: str) -> str:
    """The path of `name` on PATH, or exit naming it and `hint` (how to install it).

    For example `require_tool("x86_64-w64-mingw32-gcc", "install MinGW-w64 or llvm-mingw")`. Use this instead of
    trying one tool and then another: the build must not change with what happens to be installed."""
    found = shutil.which(name)
    if found is None:
        raise SystemExit(f"{name} is not on PATH: {hint}")
    return found
