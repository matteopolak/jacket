"""The fixed benchmark set that `wiki.py record` runs and the page lists."""
from __future__ import annotations

from dataclasses import dataclass

STARTUP, COMPILE, RUN = 'startup', 'compile', 'run'
GROUPS = (STARTUP, COMPILE, RUN)

# The code generators, in the order the page lists them; one jaic reports others after these.
BACKEND_ORDER = ('llvm', 'cranelift', 'tpde')


@dataclass(frozen=True)
class Program:
    """One program of the set. `modes` are the compile harness's: `check`, `build` and `optimized` for a compile
    row; for a run row (`group` is `run`) `build` and `optimized` name the build that is run. `project` is the
    public project it comes from (`owner/repo`), or None for a program of this repository."""
    name: str
    group: str
    what: str
    project: str | None
    modes: tuple[str, ...]

    def label(self, mode: str) -> str:
        """The mode as results and the page name it: a run row is `run-build` or `run-optimized`."""
        return f'run-{mode}' if self.group == RUN else mode


BENCHMARK_SET: tuple[Program, ...] = (
    Program('hello', STARTUP, 'one print statement: process start-up and the fixed cost of a build',
            None, ('check', 'build')),
    Program('focus', COMPILE, 'a code editor with its own UI and renderer', 'focus-editor/focus',
            ('check', 'build', 'optimized')),
    Program('forbear', COMPILE, 'a UI library and its playground app', 'gabrielmfern/forbear', ('check', 'build')),
    Program('jails', COMPILE, 'a language server for Jai', 'SogoCZE/Jails', ('check', 'build', 'optimized')),
    Program('jaison-tests', COMPILE, 'the test suite of a JSON library', 'rluba/jaison',
            ('check', 'build', 'optimized')),
    Program('ray-tracer', RUN, 'a ray tracer that prints a 1080-pixel-wide image as text', '4iwen/raytracing',
            ('build', 'optimized')),
    Program('hashlife-tests', RUN, 'the self-checks of a Game of Life engine (random soups, pattern files)',
            'danieltan1517/game_of_life_hashlife', ('build', 'optimized')),
    Program('hashlife-acorn', RUN, 'the same engine stepping the Acorn pattern for 600 frames',
            'danieltan1517/game_of_life_hashlife', ('build', 'optimized')),
    Program('jai-crypto-run', RUN, 'SHA-2 and MD5 over a generated buffer', 'smari/jai-crypto',
            ('build', 'optimized')),
    Program('jai-xml-run', RUN, 'parsing and writing a generated XML document', 'smari/jai-xml',
            ('build', 'optimized')),
    Program('jaison-run', RUN, 'parsing and writing a generated JSON document', 'rluba/jaison',
            ('build', 'optimized')),
)
BY_NAME = {program.name: program for program in BENCHMARK_SET}

# `workload/mode` as results name them, in page order, and as `compile --only` selects them.
KEYS = tuple(f'{p.name}/{p.label(mode)}' for p in BENCHMARK_SET for mode in p.modes)


def harness_keys() -> tuple[str, ...]:
    """The `workload/mode` keys of the compile harness (a run row is selected by the build it runs)."""
    return tuple(f'{p.name}/{mode}' for p in BENCHMARK_SET for mode in p.modes)


def backend_rank(backend: str) -> tuple[int, str]:
    """Sort key of a code generator: the known ones in `BACKEND_ORDER`, then others by name; no backend first.

    >>> sorted(['tpde', 'zig', 'llvm', 'cranelift', ''], key=backend_rank)
    ['', 'llvm', 'cranelift', 'tpde', 'zig']
    """
    if not backend:
        return (-1, '')
    return (BACKEND_ORDER.index(backend), backend) if backend in BACKEND_ORDER else (len(BACKEND_ORDER), backend)


def split_key(key: str) -> tuple[str, str, str]:
    """`workload/mode` or `workload/mode/backend` as (workload, mode, backend); the backend is '' for none.

    >>> split_key('focus/build/llvm'), split_key('hello/check')
    (('focus', 'build', 'llvm'), ('hello', 'check', ''))
    """
    workload, _, rest = key.partition('/')
    mode, _, backend = rest.partition('/')
    return workload, mode, backend


def order_of(key: str) -> tuple[int, str, tuple[int, str]]:
    """Where a result key sorts: the set's order, then the code generator."""
    workload, mode, backend = split_key(key)
    base = f'{workload}/{mode}'
    return (KEYS.index(base) if base in KEYS else len(KEYS), base, backend_rank(backend))
