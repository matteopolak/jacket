"""The fixed benchmark set that `wiki.py record` runs and the page lists."""
from __future__ import annotations

# (workload, what it is, modes). The keys `workload/mode` are what `compile --only` selects.
BENCHMARK_SET: tuple[tuple[str, str, tuple[str, ...]], ...] = (
    ('hello', 'one print statement: process start-up and the fixed cost of a build', ('check', 'build')),
    ('gen-2k', 'generated program, about 2 thousand lines', ('check', 'build')),
    ('gen-10k', 'generated program, about 10 thousand lines', ('check', 'build', 'optimized')),
    ('gen-60k', 'generated program, about 60 thousand lines', ('check', 'build')),
    ('run-loops', 'compile-time code that runs long loops', ('check', 'build')),
    ('insert-meta', 'compile-time code that inserts generated code', ('check', 'build')),
    ('polymorph-explosion', 'one polymorphic procedure instantiated many times', ('check', 'build')),
    ('constant-tables', 'large constant tables built at compile time', ('check', 'build')),
    ('stdlib-imports', 'imports of most of the standard library', ('check', 'build')),
)
KEYS = tuple(f'{name}/{mode}' for name, _, modes in BENCHMARK_SET for mode in modes)


def order_of(key: str) -> tuple[int, str]:
    return (KEYS.index(key), key) if key in KEYS else (len(KEYS), key)
