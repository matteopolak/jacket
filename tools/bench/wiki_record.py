"""`wiki.py record`: run the fixed benchmark set and write one platform result file.

The set is small enough for any laptop (a few minutes) and covers startup, generated programs of three sizes,
and the compile-time-heavy programs of `benchmarks/compile/`, in check, build and optimized modes. The file
holds numbers and hardware facts only: `scrub` and `assert_private` keep paths, user names and host names out.
"""
from __future__ import annotations

import argparse
import contextlib
import getpass
import io
import json
import os
import re
import socket
import sys
import tempfile
from pathlib import Path

from bench import cmd_compile, wiki_release
from bench.results import Report, Result, Status, load_report
from bench.stages import Bucket
from bench.wiki_host import platform_name, probe
from bench.wiki_set import KEYS, order_of
from repo_output import output_dir
from toolkit.repo import ROOT

FORMAT = 2

# Source lines per second is reported for these stages and for the whole compile.
RATE_STAGES = ('front end', 'codegen')


# ----------------------------------------------------------------------------------------- privacy

PATH_LIKE = re.compile(r'(?:[A-Za-z]:\\|\\\\|/(?:Users|home|private|var|tmp|root|Volumes|mnt)/|~/)[^\s"\']*[^\s"\'.,;:)]')


def private_values() -> list[str]:
    """Strings that identify this machine or its owner: the home folder, the checkout, the temp folder,
    the user name and the host name (each as given and with links resolved)."""
    values = []
    for path in (Path.home(), ROOT, Path(tempfile.gettempdir())):
        values += [str(path), str(path.resolve())]
    for name in (safely(getpass.getuser), safely(socket.gethostname)):
        if name and len(name) >= 3:
            values.append(name)
    return sorted({v for v in values if len(v) >= 3 and v not in ('/', '/tmp')}, key=len, reverse=True)


def safely(function) -> str:
    try:
        return function()
    except (OSError, KeyError, ImportError):
        return ''


def scrub(text: str, limit: int = 300) -> str:
    """`text` without anything path-like or machine-specific, cut to `limit` characters.

    >>> scrub('cannot read ~/project/a.jai: denied')
    'cannot read <path>: denied'
    """
    for value in private_values():
        text = text.replace(value, '<path>')
    text = PATH_LIKE.sub('<path>', text)
    return text[:limit]


def leaks(data, values: list[str] | None = None) -> list[str]:
    """What in the JSON-like `data` still names the machine or its owner (empty when it is clean)."""
    values = private_values() if values is None else values
    found = []
    if isinstance(data, str):
        found += [f'{value!r} in {data[:60]!r}' for value in values if value.lower() in data.lower()]
        if PATH_LIKE.search(data):
            found.append(f'a path in {data[:60]!r}')
    elif isinstance(data, dict):
        for key, value in data.items():
            found += leaks(key, values) + leaks(value, values)
    elif isinstance(data, list):
        for value in data:
            found += leaks(value, values)
    return found


def assert_private(data) -> None:
    """Refuse a result that would publish a path, user name or host name."""
    problems = leaks(data)
    if problems:
        raise ValueError('the result names this machine, so it is not written: ' + '; '.join(problems[:5]))


# ------------------------------------------------------------------------------------------ results

def stat_json(stat) -> dict:
    return {'n': stat.n, 'median': round(stat.median, 6), 'min': round(stat.min, 6), 'max': round(stat.max, 6),
            'mad': round(stat.mad, 6)}


def rates(source_lines: int, stages: dict, wall: float) -> dict[str, float]:
    """Source lines per second through each stage in `RATE_STAGES` and through the whole compile ('total').

    >>> rates(1000, {'front end': 0.5, 'codegen': 0.25}, 2.0)
    {'front end': 2000.0, 'codegen': 4000.0, 'total': 500.0}
    """
    if not source_lines:
        return {}
    found = {name: source_lines / stages[name] for name in RATE_STAGES if stages.get(name, 0) > 0}
    if wall > 0:
        found['total'] = source_lines / wall
    return {name: round(rate, 1) for name, rate in found.items()}


def entry(result: Result) -> dict:
    """One workload and mode: the spread of wall, CPU and memory, each stage, and facts about the program."""
    if result.status is not Status.OK or not result.wall:
        return {'status': result.status.value, 'reason': scrub(result.reason)}
    stages = {name: stat for name, stat in result.detail.items() if name != Bucket.TOTAL.value}
    source = result.info.get('source', {})
    data: dict = {'status': 'ok', 'wall': stat_json(result.wall), 'cpu': stat_json(result.cpu),
                  'rss_mib': stat_json(result.rss_mib),
                  'stages': {name: stat_json(stat) for name, stat in stages.items()},
                  'source': {name: source[name] for name in ('files', 'lines', 'procs', 'structs', 'bytes')
                             if name in source}}
    medians = {name: stat.median for name, stat in stages.items()}
    if found := rates(source.get('lines', 0), medians, result.wall.median):
        data['lines_per_second'] = found
    for name, key in (('binary_bytes', 'executable_bytes'), ('codegen_ir_instructions', 'ir_instructions')):
        if result.info.get(name):
            data[key] = result.info[name]
    return data


def platform_result(report: Report, where: Path, release: str) -> dict:
    """The file `publish` takes: the report's results by `workload/mode`, with the host and jaic blocks."""
    subject = next(iter(report.subjects.values()), {})
    results = {}
    for key, result in report.results.items():
        workload, mode, _compiler = key.rsplit('/', 2)
        results[f'{workload}/{mode}'] = entry(result)
    data = {'format': FORMAT, 'platform': platform_name(), 'date': report.date,
            'jaic': {'release': release, 'version': scrub(subject.get('version') or '') or None},
            'host': probe(where),
            'settings': {'repeat': report.settings.get('repeat'), 'warmup': report.settings.get('warmup')},
            'results': dict(sorted(results.items(), key=lambda item: order_of(item[0])))}
    assert_private(data)
    return data


# ----------------------------------------------------------------------------------------- command

def add_arguments(parser: argparse.ArgumentParser) -> None:
    parser.add_argument('--release', default=None, help='the release to time, such as v0.45.0 (default: the latest)')
    parser.add_argument('--out', type=Path, default=None,
                        help='the result file (default: <output folder>/bench/wiki-<platform>.json)')
    parser.add_argument('--repeat', type=int, default=5, help='timed runs per result (the median is recorded)')
    parser.add_argument('--warmup', type=int, default=1, help='untimed runs first')
    parser.add_argument('--only', default='', help='comma-separated substrings of workload/mode keys (for a quick check)')
    parser.add_argument('--timeout', type=float, default=900, help='seconds before a single run is killed')
    parser.add_argument('--no-sandbox', action='store_true', help='run without the benchmark sandbox')
    parser.add_argument('--list', action='store_true', help='print the benchmark set and exit')


def compile_arguments(args: argparse.Namespace, scratch: Path, compiler: Path) -> argparse.Namespace:
    """The arguments `bench.py compile` would parse for this set, writing into `scratch`."""
    parser = argparse.ArgumentParser()
    cmd_compile.add_arguments(parser)
    only = ','.join(key for key in KEYS if not args.only or any(t in key for t in args.only.split(',') if t))
    argv = ['--only', only, '--repeat', str(args.repeat), '--warmup', str(args.warmup),
            '--timeout', str(args.timeout), '--out', str(scratch / 'compile.json'),
            '--markdown', str(scratch / 'compile.md'), '--compiler', f'jaic={compiler}']
    if args.no_sandbox:
        argv.append('--no-sandbox')
    return parser.parse_args(argv)


def run(args: argparse.Namespace) -> int:
    if args.list:
        for key in KEYS:
            print(key)
        return 0
    out = args.out or output_dir('bench', f'wiki-{platform_name()}.json')
    release = args.release or wiki_release.latest()
    compiler = wiki_release.jaic(release, platform_name())
    # The release uses the standard library and native libraries shipped beside it, not the checkout's.
    for name in ('JAIC_STDLIB', 'JAIC_NATIVE_LIBS'):
        os.environ.pop(name, None)
    with tempfile.TemporaryDirectory(prefix='bench-wiki-') as scratch_name:
        scratch = Path(scratch_name)
        with contextlib.redirect_stdout(io.StringIO()):  # the compile summary; progress goes to stderr
            status = cmd_compile.run(compile_arguments(args, scratch, compiler))
        report = load_report(scratch / 'compile.json')
    data = platform_result(report, Path(tempfile.gettempdir()), release)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(data, indent=2) + '\n', encoding='utf-8')
    failed = [key for key, value in data['results'].items() if value['status'] != 'ok']
    print(f'wrote {out}', file=sys.stderr)
    if failed:
        print('not recorded: ' + ', '.join(failed), file=sys.stderr)
    return 1 if failed else status
