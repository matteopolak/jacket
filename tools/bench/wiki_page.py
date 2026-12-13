"""`wiki.py render`: the wiki's Benchmarks page from the platform result files, deterministically.

The page depends only on the files in `benchmarks/`: the same files give the same text, so a publish that
changes nothing makes no commit.
"""
from __future__ import annotations

import json
from pathlib import Path

from bench.wiki_set import BENCHMARK_SET, order_of

PAGE = 'Benchmarks.md'
FOLDER = 'benchmarks'
MISSING = '-'

INTRO = '''# Benchmarks

How fast `jaic` compiles, measured on the machines of the people who build it. Each platform has its own
result file in `benchmarks/`; this page is generated from them and is not edited by hand.

Each row compiles one program with `jaic`, `check` (parse, type check, run compile-time code, write nothing),
`build` (an unoptimized executable) or `optimized` (`-o`). The numbers are medians over several timed runs
after a warm-up run, taken from a release build, with the compiler's own `-timings` report split into stages.
Wall time is the whole process, CPU time is user plus system time of the compiler and what it started,
and peak memory is the largest resident size. Lines per second counts the program's own non-blank, non-comment
source lines. Numbers from different machines are not comparable beyond their order of magnitude.

To add or refresh a platform, run `python3 tools/bench/wiki.py record` on it and publish the file with
`wiki.py publish` (see `docs/tools/wiki-benchmarks.md` in the repository).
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


def span(stat: dict | None) -> str:
    """The min-max range of a timing, in one unit: `1.20-1.31 s`.

    >>> span({'min': 1.2, 'max': 1.31})
    '1.20-1.31 s'
    """
    if not stat:
        return MISSING
    low, high = seconds(stat['min']), seconds(stat['max'])
    same_unit = low.rsplit(' ', 1)[-1] == high.rsplit(' ', 1)[-1]
    return f"{low.rsplit(' ', 1)[0]}-{high}" if same_unit else f'{low}-{high}'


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


def split_key(key: str) -> tuple[str, str]:
    workload, _, mode = key.partition('/')
    return workload, mode


def all_keys(files: dict[str, dict]) -> list[str]:
    keys = {key for data in files.values() for key in data.get('results', {})}
    return sorted(keys, key=order_of)


def text_or_missing(value) -> str:
    return MISSING if value in (None, '') else str(value)


def hardware(files: dict[str, dict]) -> str:
    def row(label: str, pick) -> list[str]:
        return [label, *[pick(data.get('host') or {}) for data in files.values()]]

    def cores(host: dict) -> str:
        if host.get('cores') and host.get('threads'):
            return f"{host['cores']} / {host['threads']}"
        return text_or_missing(host.get('cores') or host.get('threads'))

    def memory(host: dict) -> str:
        return MISSING if host.get('ram_gib') is None else f"{host['ram_gib']:g} GiB"

    def system(host: dict) -> str:
        return ' '.join(p for p in (host.get('os'), host.get('os_version')) if p) or MISSING

    rows = [row('System', system), row('Architecture', lambda h: text_or_missing(h.get('arch'))),
            row('CPU', lambda h: text_or_missing(h.get('cpu'))), row('Cores / threads', cores),
            row('Memory', memory), row('Disk', lambda h: text_or_missing(h.get('disk')))]
    return table(['', *files], rows)


def workloads(files: dict[str, dict]) -> str:
    """What each workload is and how big, from the first platform that ran it."""
    rows = []
    for name, what, _modes in BENCHMARK_SET:
        source = next((r['source'] for data in files.values() for key, r in data.get('results', {}).items()
                       if split_key(key)[0] == name and r.get('source')), None)
        if source or any(split_key(k)[0] == name for k in all_keys(files)):
            source = source or {}
            rows.append([f'`{name}`', what, count(source.get('lines')), count(source.get('procs')),
                         count(source.get('structs'))])
    return table(['Workload', 'What it is', 'Lines', 'Procedures', 'Types'], rows, left=2)


def overview(files: dict[str, dict]) -> str:
    headers = ['Workload', 'Mode']
    for platform in files:
        headers += [f'{platform} wall', f'{platform} memory']
    rows = []
    for key in all_keys(files):
        workload, mode = split_key(key)
        row = [f'`{workload}`', mode]
        for data in files.values():
            result = data.get('results', {}).get(key)
            if result and result.get('status') == 'ok':
                row += [seconds(median(result, 'wall')), mebibytes(median(result, 'rss_mib'))]
            else:
                row += [result['status'] if result else MISSING, MISSING]
        rows.append(row)
    return table(headers, rows, left=2)


STAGE_ORDER = ('front end', 'compile-time execution', 'codegen', 'link', 'other')


def stage_names(results: dict) -> list[str]:
    found = {name for r in results.values() for name in r.get('stages', {})}
    return [n for n in STAGE_ORDER if n in found] + sorted(found - set(STAGE_ORDER))


def platform_section(platform: str, data: dict) -> str:
    results = data.get('results', {})
    keys = sorted(results, key=order_of)
    jaic, settings = data.get('jaic') or {}, data.get('settings') or {}
    run = f"Run on {(data.get('date') or 'an unknown date')[:10]}"
    if jaic.get('version'):
        run += f" with {jaic['version']}"
    if jaic.get('commit'):
        run += f" (commit {jaic['commit']}{', with local changes' if jaic.get('dirty') else ''})"
    facts = [run]
    if settings.get('repeat'):
        facts.append(f"{settings['repeat']} timed runs per row after {settings.get('warmup') or 0} warm-up")
    parts = [f'## {platform}', '', ', '.join(facts) + '.', '']

    timing = []
    for key in keys:
        r = results[key]
        workload, mode = split_key(key)
        if r.get('status') != 'ok':
            timing.append([f'`{workload}`', mode, r.get('status', MISSING), *[MISSING] * 4])
            continue
        timing.append([f'`{workload}`', mode, seconds(median(r, 'wall')), span(r.get('wall')),
                       seconds(median(r, 'cpu')), mebibytes(median(r, 'rss_mib')), size(r.get('executable_bytes'))])
    parts += ['### Time and memory', '',
              table(['Workload', 'Mode', 'Wall', 'Range', 'CPU', 'Peak memory', 'Executable'], timing, left=2), '']

    names = stage_names(results)
    if names:
        rows = []
        for key in keys:
            r = results[key]
            if r.get('status') == 'ok':
                workload, mode = split_key(key)
                rows.append([f'`{workload}`', mode, *[seconds(median(r, 'stages', n)) for n in names]])
        parts += ['### Compile stages', '',
                  'Median seconds per stage of `jaic -timings`. Compile-time execution can overlap code generation of '
                  'programs that build other programs, so stages may add up to more than the wall time.', '',
                  table(['Workload', 'Mode', *[n.capitalize() for n in names]], rows, left=2), '']

    rows = []
    for key in keys:
        r = results[key]
        if r.get('status') == 'ok':
            workload, mode = split_key(key)
            rate = r.get('lines_per_second') or {}
            rows.append([f'`{workload}`', mode, count(rate.get('front end')), count(rate.get('codegen')),
                         count(rate.get('total')), count(r.get('ir_instructions'))])
    if rows:
        parts += ['### Throughput', '',
                  'Source lines per second through each stage and through the whole compile, and the IR instructions '
                  'handed to code generation.', '',
                  table(['Workload', 'Mode', 'Front end lines/s', 'Codegen lines/s', 'Overall lines/s', 'IR instructions'],
                        rows, left=2), '']
    failed = [f"`{key}` {results[key].get('status')}: {results[key].get('reason') or 'no reason given'}"
              for key in keys if results[key].get('status') != 'ok']
    if failed:
        parts += ['Not recorded:', '', *[f'- {line}' for line in failed], '']
    return '\n'.join(parts)


def render(files: dict[str, dict]) -> str:
    """The whole page for result files by platform name (sorted by name)."""
    files = dict(sorted(files.items()))
    if not files:
        return INTRO + '\nNo results have been published yet.\n'
    parts = [INTRO, '## Hardware', '', hardware(files), '', '## Workloads', '', workloads(files), '',
             '## Overview', '', 'Median wall time and peak memory of one compile.', '', overview(files), '']
    parts += [platform_section(platform, data) for platform, data in files.items()]
    return '\n'.join(parts).rstrip('\n') + '\n'


def write(wiki: Path) -> Path:
    """Write `Benchmarks.md` in the wiki checkout `wiki` from its `benchmarks/` folder."""
    page = wiki / PAGE
    page.write_text(render(load(wiki / FOLDER)), encoding='utf-8')
    return page
