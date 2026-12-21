"""The code generators a release's `jaic` can build with, found by asking it.

`jaic -backend` names the ones it knows in its usage error. A release built without one of them (TPDE is only in x86-64
Linux builds) fails to build with it, and one that cannot write a mode (Cranelift writes no optimized builds) has
LLVM write it and says so under `-verbose`. So the set comes from the binary: the names from the usage error,
then each (mode, name) pair for which a one-line program is built by that very code generator.
"""
from __future__ import annotations

import re
import shutil
import subprocess
import tempfile
from pathlib import Path

from bench.dialects import JaicDialect, Mode
from bench.workloads import COMPILE_PROGRAMS

NOT_A_BACKEND = 'no-such-backend'
NAMES = re.compile(r'`-backend` takes (.+?), not `')
TIMEOUT = 120


def parse_names(text: str) -> list[str]:
    """The code generators in jaic's usage error for an unknown `-backend`.

    >>> parse_names("error[cli-usage]: `-backend` takes llvm, cranelift or tpde, not `x`")
    ['llvm', 'cranelift', 'tpde']
    >>> parse_names('error: something else')
    []

    `direct` is by name only and not a column of the wiki yet, so it is not listed:

    >>> parse_names("error[cli-usage]: `-backend` takes llvm, cranelift, tpde or direct, not `x`")
    ['llvm', 'cranelift', 'tpde']
    """
    found = NAMES.search(text)
    names = re.split(r',\s*|\s+or\s+', found[1]) if found else []
    return [name for name in names if name != 'direct']


def build_flags(mode: str) -> list[str]:
    return JaicDialect.MODE_FLAGS[Mode(mode)]


def supported(jaic: Path, modes: tuple[str, ...] = ('build', 'optimized')) -> dict[str, list[str]]:
    """For each of `modes`, the code generators `jaic` builds the start-up program with, in the order it names them.
    Raises ValueError when `jaic` names none."""
    with tempfile.TemporaryDirectory(prefix='bench-backends-') as scratch_name:
        scratch = Path(scratch_name)
        shutil.copy(COMPILE_PROGRAMS / 'hello.jai', scratch / 'hello.jai')

        def jaic_run(*flags: str) -> subprocess.CompletedProcess:
            return subprocess.run([str(jaic), 'hello.jai', *flags], cwd=scratch, capture_output=True, text=True,
                                  timeout=TIMEOUT, stdin=subprocess.DEVNULL, encoding='utf-8')

        unknown = jaic_run('-backend', NOT_A_BACKEND)
        names = parse_names(unknown.stderr + unknown.stdout)
        if not names:
            raise ValueError('this jaic does not say which code generators it has (`-backend` usage error)')
        def builds_with(mode: str, name: str) -> bool:
            done = jaic_run(*build_flags(mode), '-backend', name, '-verbose', '-exe', str(scratch / 'hello'))
            used = JaicDialect.BACKEND_LINE.search(done.stderr + done.stdout)
            return done.returncode == 0 and bool(used) and used[1] == name

        return {mode: [name for name in names if builds_with(mode, name)] for mode in modes}
