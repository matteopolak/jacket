"""`wiki.py render`: the wiki's Benchmarks page from the platform result files, deterministically.

The page depends only on the files in `benchmarks/`: the same files give the same text, so a publish that
changes nothing makes no commit.
"""
from __future__ import annotations

import json
from dataclasses import dataclass
from pathlib import Path
from typing import Callable

from bench.wiki_release import REPO
from bench.wiki_set import BENCHMARK_SET, COMPILE, RUN, STARTUP, order_of, split_key

PAGE = 'Benchmarks.md'
FOLDER = 'benchmarks'
MISSING = '-'

INTRO = '''# Benchmarks

How fast `jaic` compiles real Jai projects and how fast the programs it builds run, on each platform a maintainer has
recorded. Every number is the median of several timed runs after a warm-up run, measured with the `jaic` build
named in the hardware table, a release or a commit of `main`, built with the release profile. The programs come
from public Jai projects.

A compile row builds a project with `jaic`: `check` parses, type checks and runs compile-time code and writes
nothing; `build` writes an unoptimized executable; `optimized` is `build` with `-o`. A run row runs an executable
that `jaic` built once; its mode says which build. Builds and runs are timed once for each code generator the
build has (`-backend`); a check generates no code, so its backend is `none`.

Wall time is the whole process. CPU time is user plus system time of the process and what it started. Memory is the
largest resident size. Every table has a row per program, mode and backend and a column per platform, and the best
value of a row is bold when more than one platform has one: the lowest time, memory or size, the highest
throughput. Platforms differ in hardware, so a column compares machines as much as compilers.
'''


# ------------------------------------------------------------------------------------------ units

def seconds(value: float | None) -> str:
    """A duration with the unit that keeps three or four digits: `85 us`, `12.3 ms`, `450 ms`, `2.41 s`, `31.5 s`.

    >>> [seconds(v) for v in (0.000085, 0.0123, 0.45, 2.414, 31.52, 125.0, None)]
    ['85 us', '12.3 ms', '450 ms', '2.41 s', '31.5 s', '125 s', '-']
    """
    if value is None:
        return MISSING
    if value < 0.001:
        return f'{value * 1e6:.0f} us'
    if value < 0.1:
        return f'{value * 1e3:.1f} ms'
    if value < 1:
        return f'{value * 1e3:.0f} ms'
    if value < 10:
        return f'{value:.2f} s'
    if value < 100:
        return f'{value:.1f} s'
    return f'{value:.0f} s'


def mebibytes(value: float | None) -> str:
    """Memory: `0.9 MiB`, `85 MiB`, `1.25 GiB`.

    >>> [mebibytes(v) for v in (0.9, 85.4, 1280, None)]
    ['0.9 MiB', '85 MiB', '1.25 GiB', '-']
    """
    if value is None:
        return MISSING
    if value >= 1024:
        return f'{value / 1024:.2f} GiB'
    return f'{value:.1f} MiB' if value < 10 else f'{value:.0f} MiB'


def size(value: int | None) -> str:
    """A file size: `812 KiB`, `4.2 MiB`.

    >>> [size(v) for v in (512, 831488, 4400000, None)]
    ['512 B', '812 KiB', '4.2 MiB', '-']
    """
    if value is None:
        return MISSING
    if value < 1024:
        return f'{value} B'
    if value < 1024 * 1024:
        return f'{value / 1024:.0f} KiB'
    return f'{value / 2**20:.1f} MiB'


def count(value: float | None) -> str:
    """A count or a rate, with k and M: `850`, `12.3k`, `1.2M`.

    >>> [count(v) for v in (850, 12345, 1_234_567, None)]
    ['850', '12.3k', '1.2M', '-']
    """
    if value is None:
        return MISSING
    if value < 1000:
        return f'{value:.0f}'
    if value < 100_000:
        return f'{value / 1000:.1f}k'
    if value < 1_000_000:
        return f'{value / 1000:.0f}k'
    return f'{value / 1e6:.1f}M'


def table(headers: list[str], rows: list[list[str]], left: int = 1) -> str:
    """A Markdown table; the first `left` columns are left-aligned, the rest right-aligned."""
    align = ['---'] * left + ['---:'] * (len(headers) - left)
    lines = ['| ' + ' | '.join(headers) + ' |', '|' + '|'.join(align) + '|']
    return '\n'.join(lines + ['| ' + ' | '.join(row) + ' |' for row in rows])


def median(data: dict, *path: str) -> float | None:
    """`data[path...]['median']`, or None when any step is missing."""
    for step in path:
        data = data.get(step) if isinstance(data, dict) else None
    return data.get('median') if isinstance(data, dict) else None


# ------------------------------------------------------------------------------------------- page

def load(folder: Path) -> dict[str, dict]:
    """The result files in `folder`, by platform name."""
    files = {}
    for path in sorted(folder.glob('*.json')):
        data = json.loads(path.read_text(encoding='utf-8'))
        files[data.get('platform') or path.stem] = data
    return files


def all_keys(files: dict[str, dict]) -> list[str]:
    keys = {key for data in files.values() for key in data.get('results', {})}
    return sorted(keys, key=order_of)


def is_run(key: str) -> bool:
    return split_key(key)[1].startswith('run-')


def build(data: dict) -> str:
    """The `jaic` timed: the release tag, or `main@` and the first nine characters of the commit, linked to it.

    >>> build({'jaic': {'release': 'v0.45.0'}})
    'v0.45.0'
    >>> build({'jaic': {'commit': '0123456789abcdef0123456789abcdef01234567'}})
    '[main@012345678](https://github.com/matteopolak/jacket/commit/0123456789abcdef0123456789abcdef01234567)'
    """
    jaic = data.get('jaic') or {}
    if jaic.get('release'):
        return str(jaic['release'])
    if jaic.get('commit'):
        sha = str(jaic['commit'])
        return f'[main@{sha[:9]}](https://github.com/{REPO}/commit/{sha})'
    return MISSING


def text_or_missing(value) -> str:
    return MISSING if value in (None, '') else str(value)


def hardware(files: dict[str, dict]) -> str:
    def row(label: str, pick) -> list[str]:
        return [label, *[pick(data) for data in files.values()]]

    def host(name: str):
        return lambda data: text_or_missing((data.get('host') or {}).get(name))

    def cores(data: dict) -> str:
        found = data.get('host') or {}
        if found.get('cores') and found.get('threads'):
            return f"{found['cores']} / {found['threads']}"
        return text_or_missing(found.get('cores') or found.get('threads'))

    def memory(data: dict) -> str:
        ram = (data.get('host') or {}).get('ram_gib')
        return MISSING if ram is None else f'{ram:g} GiB'

    def system(data: dict) -> str:
        found = data.get('host') or {}
        return ' '.join(p for p in (found.get('os'), found.get('os_version')) if p) or MISSING

    def runs(data: dict) -> str:
        settings = data.get('settings') or {}
        if not settings.get('repeat'):
            return MISSING
        return f"{settings['repeat']} after {settings.get('warmup') or 0} warm-up"

    rows = [row('System', system), row('Architecture', host('arch')), row('CPU', host('cpu')),
            row('Cores / threads', cores), row('Memory', memory), row('Disk', host('disk')),
            row('jaic', build),
            row('Recorded', lambda d: text_or_missing((d.get('date') or '')[:10])), row('Timed runs', runs)]
    return table(['', *files], rows)


KINDS = {STARTUP: 'start-up', COMPILE: 'compile', RUN: 'run'}


def programs(files: dict[str, dict]) -> str:
    """What each program is and how big, from the first platform that ran it."""
    rows = []
    for program in BENCHMARK_SET:
        results = [r for data in files.values() for key, r in data.get('results', {}).items()
                   if split_key(key)[0] == program.name]
        if not results:
            continue
        source = next((r['source'] for r in results if r.get('source')), {})
        origin = f'[{program.project}](https://github.com/{program.project})' if program.project else MISSING
        rows.append([f'`{program.name}`', KINDS[program.group], program.what, origin, count(source.get('lines')),
                     count(source.get('procs')), count(source.get('structs'))])
    return table(['Program', 'Kind', 'What it is', 'Source', 'Lines', 'Procedures', 'Types'], rows, left=4)


@dataclass(frozen=True)
class Measure:
    """One statistic: how to read it from a result, how to show it, and whether the lowest or highest is best."""
    title: str
    pick: Callable[[dict], float | None]
    show: Callable[[float | None], str]
    lowest_is_best: bool = True


def of_median(*path: str) -> Callable[[dict], float | None]:
    return lambda result: median(result, *path)


def executable_size(result: dict) -> float | None:
    return result.get('executable_bytes')


def rate(name: str) -> Callable[[dict], float | None]:
    return lambda result: (result.get('lines_per_second') or {}).get(name)


STAGE_ORDER = ('front end', 'compile-time execution', 'codegen', 'link', 'other')
STAGE_TITLES = {'codegen': 'Code generation'}


def stage_names(results: dict) -> list[str]:
    found = {name for r in results.values() for name in r.get('stages', {})}
    return [n for n in STAGE_ORDER if n in found] + sorted(found - set(STAGE_ORDER))


def compile_measures(files: dict[str, dict]) -> list[Measure]:
    stages = [name for name in stage_names({k: r for data in files.values() for k, r in data.get('results', {}).items()})
              if name != 'other']
    return [Measure('Wall time', of_median('wall'), seconds), Measure('CPU time', of_median('cpu'), seconds),
            Measure('Peak memory', of_median('rss_mib'), mebibytes),
            *[Measure(STAGE_TITLES.get(name, name.capitalize()), of_median('stages', name), seconds) for name in stages],
            Measure('Source lines per second', rate('total'), count, lowest_is_best=False),
            Measure('Front end lines per second', rate('front end'), count, lowest_is_best=False),
            Measure('Executable size', executable_size, size)]


RUN_MEASURES = [Measure('Run time', of_median('wall'), seconds), Measure('CPU time', of_median('cpu'), seconds),
                Measure('Peak memory', of_median('rss_mib'), mebibytes), Measure('Executable size', executable_size, size)]


def cell(value: float | None, result: dict | None, measure: Measure, best: float | None) -> str:
    """One table cell: the value (bold when it is the row's best), or why there is none."""
    if value is None:
        return result['status'] if result and result.get('status') != 'ok' else MISSING
    text = measure.show(value)
    return f'**{text}**' if best is not None and value == best else text


def statistic(files: dict[str, dict], keys: list[str], measure: Measure) -> str | None:
    """The table of `measure` over `keys`, or None when no platform has it for any of them."""
    rows = []
    for key in keys:
        results = [data.get('results', {}).get(key) for data in files.values()]
        values = [measure.pick(r) if r and r.get('status') == 'ok' else None for r in results]
        found = [v for v in values if v is not None]
        if not found:
            continue
        best = (min if measure.lowest_is_best else max)(found) if len(found) > 1 else None
        workload, mode, backend = split_key(key)
        rows.append([f'`{workload}`', mode.removeprefix('run-'), backend or 'none',
                     *[cell(v, r, measure, best) for v, r in zip(values, results)]])
    if not rows:
        return None
    return table(['Program', 'Mode', 'Backend', *files], rows, left=3)


def section(title: str, files: dict[str, dict], keys: list[str], measures: list[Measure], note: str = '') -> list[str]:
    parts = []
    for measure in measures:
        found = statistic(files, keys, measure)
        if found:
            parts += [f'### {measure.title}', '', found, '']
    return [f'## {title}', '', *([note, ''] if note else []), *parts] if parts else []


def not_recorded(files: dict[str, dict]) -> list[str]:
    lines = [f"- {platform}, `{key}`: {r.get('status')}, {r.get('reason') or 'no reason given'}"
             for platform, data in files.items()
             for key, r in sorted(data.get('results', {}).items(), key=lambda item: order_of(item[0]))
             if r.get('status') != 'ok']
    lines += [f'- {platform}, `{key}`: written by {used}, not by the code generator asked for'
              + (f' ({reason})' if (reason := (data.get('fallback_reasons') or {}).get(key)) else '')
              for platform, data in files.items() for key, used in (data.get('fallbacks') or {}).items()]
    return ['## Not recorded', '', *lines, ''] if lines else []


def render(files: dict[str, dict]) -> str:
    """The whole page for result files by platform name (sorted by name)."""
    files = dict(sorted(files.items()))
    if not files:
        return INTRO + '\nNo results have been published yet.\n'
    keys = all_keys(files)
    parts = [INTRO, '## Hardware', '', hardware(files), '', '## Programs', '', programs(files), '']
    parts += section('Compiling', files, [k for k in keys if not is_run(k)], compile_measures(files),
                     'Compile-time execution can overlap code generation, so the stages of a build can add up to '
                     'more than its wall time.')
    parts += section('Running', files, [k for k in keys if is_run(k)], RUN_MEASURES)
    parts += not_recorded(files)
    return '\n'.join(parts).rstrip('\n') + '\n'


def write(wiki: Path) -> Path:
    """Write `Benchmarks.md` in the wiki checkout `wiki` from its `benchmarks/` folder."""
    page = wiki / PAGE
    page.write_text(render(load(wiki / FOLDER)), encoding='utf-8')
    return page
