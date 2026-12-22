"""Confines upstream corpus programs: jaic compiling them (compile-time code runs), and the programs it builds.

The sources are third-party and unreviewed, so every invocation runs inside `bench.sandbox.Sandbox`:
no network, writes only to the case's scratch and working directories, reads limited to the system,
the jaic build, the stdlib, the native libraries and the upstream sources. macOS uses sandbox-exec
and Linux bwrap, Windows an AppContainer (`bench.sandbox` puts it behind the same command prefix).
Outside CI a platform without a sandbox refuses upstream cases unless `--no-sandbox` is passed.
"""


import os
import sys
import tempfile
from pathlib import Path

from bench.sandbox import Sandbox, environment, without_credentials
from toolkit import llvm
from toolkit.repo import library_reads


class Unsandboxed(Exception):
    """Upstream cases may not run here without a sandbox."""


def in_ci(env=None) -> bool:
    env = os.environ if env is None else env
    return bool(env.get("CI") or env.get("GITHUB_ACTIONS"))


def policy(no_sandbox: bool, env=None, available=Sandbox.available) -> bool:
    """Whether upstream commands run inside a sandbox. Raises Unsandboxed when they could not be
    confined and that was not asked for explicitly (`--no-sandbox`) or excused (a CI runner)."""
    if no_sandbox:
        return False
    reason = available()
    if not reason:
        return True
    if in_ci(env):
        return False
    raise Unsandboxed(f"upstream cases need a sandbox ({reason}); pass --no-sandbox to run them unconfined")


def native_library_paths(env=None) -> list[Path]:
    env = os.environ if env is None else env
    return [Path(p) for p in env.get("JAIC_NATIVE_LIBS", "").split(os.pathsep) if p]


def jaic_reads(jaic: str, stdlib: Path, upstream: Path, env=None) -> list[Path]:
    """What jaic and its programs may read: the build tree around the binary (native libraries,
    runtime helpers), the stdlib, the native libraries, the upstream sources and the LLVM install."""
    binary = Path(jaic).resolve()
    # The interpreter: setup commands are `python3 -c` patches, and its framework or toolcache
    # install lies outside the system paths.
    return [binary.parent.parent, *library_reads(stdlib), upstream, *native_library_paths(env), Path(sys.base_prefix), *llvm_prefixes(env)]


def llvm_prefixes(env=None) -> list[Path]:
    """The LLVM install jaic takes `clang` and the linker from when it builds a program: the folder
    `LLVM_SYS_<version>_PREFIX` or `LLVM_PREFIX` names, when it is not under the system paths."""
    env = os.environ if env is None else env
    named = (env.get(llvm.sys_prefix_var()), env.get("LLVM_PREFIX"))
    return [Path(value) for value in named if value and Path(value).is_dir()]


def make_sandbox(reads, writes, loopback=False) -> Sandbox:
    return Sandbox(reads=[Path(p) for p in reads], writes=[Path(p) for p in writes], loopback=loopback)


def confine(sandbox, scratch: Path, command: list[str], env: dict | None = None):
    """The command (and environment) to run it under: wrapped, without the caller's credentials and
    with temporary files and jaic's cache redirected into `scratch`; unchanged when `sandbox` is None."""
    if sandbox is None:
        return command, env
    redirected = environment(scratch)
    inner = without_credentials(env if env is not None else os.environ)
    names = ["TMPDIR", "JAIC_CACHE_DIR"]
    if sys.platform == "win32":
        from bench.winsandbox import developer_prompt

        # A container cannot search for Visual Studio, and Windows programs read `TEMP` and `TMP`.
        inner.update(developer_prompt())
        names += ["TEMP", "TMP"]
    inner.update({name: redirected[name] for name in names})
    return sandbox.wrap(command), inner


def scratch_dir(label: str) -> Path:
    return Path(tempfile.mkdtemp(prefix=f"upstream-sandbox-{label}-"))
