"""`wiki.py record`: run the fixed benchmark set and write one platform result file.

The set (`wiki_set.py`) is a start-up program, real projects to compile and real programs to run, from the
public corpus. Compile rows are timed in check, build and optimized modes; a build or run row is recorded once per
code generator the build supports (`wiki_backends.py`). The `jaic` timed is a published release's (`--release`,
the default is the latest) or one built from this checkout (`--jaic`, recorded by its commit). The corpus is
untrusted, so everything runs in the benchmark sandbox. The file holds numbers and hardware facts only: `scrub` and `assert_private` keep paths,
user names and host names out.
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
import subprocess
import sys
import tempfile
from pathlib import Path

from bench import cmd_compile, wiki_backends, wiki_release
from bench.results import Report, Result, Status, load_report
from bench.sandbox import Sandbox
from bench.stages import Bucket
from bench.wiki_host import platform_name, probe
from bench.wiki_set import BY_NAME, KEYS, harness_keys, order_of
from repo_output import output_dir, shared_output_dir
from toolkit.repo import ROOT

FORMAT = 3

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


def occurrence(value: str) -> re.Pattern:
    """A pattern for `value` as a whole token: a host name `macbook` is found in `on macbook` but `mac` is not
    found in `macOS`, and a user name is not found inside a longer word.

    >>> bool(occurrence('mac').search('macOS')), bool(occurrence('mac').search('an Apple Mac'))
    (False, True)
    """
    return re.compile(r'(?<![A-Za-z0-9])' + re.escape(value) + r'(?![A-Za-z0-9])', re.IGNORECASE)


def scrub(text: str, limit: int = 300) -> str:
    """`text` without anything path-like or machine-specific, cut to `limit` characters.

    >>> scrub('cannot read ~/project/a.jai: denied')
    'cannot read <path>: denied'
    """
    for value in private_values():
        text = occurrence(value).sub('<path>', text)
    text = PATH_LIKE.sub('<path>', text)
    return text[:limit]


def leaks(data, values: list[str] | None = None) -> list[str]:
    """What in the JSON-like `data` still names the machine or its owner (empty when it is clean)."""
    values = private_values() if values is None else values
    found = []
    if isinstance(data, str):
        found += [f'{value!r} in {data[:60]!r}' for value in values if occurrence(value).search(data)]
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


def result_key(key: str) -> tuple[str, str]:
    """A report key `workload/mode/compiler` as the result file's key and the code generator: the compiler is
    named `jaic` (no code generator) or `jaic.<backend>`.

    >>> result_key('focus/build/jaic.llvm'), result_key('hello/check/jaic')
    (('focus/build/llvm', 'llvm'), ('hello/check', ''))
    """
    workload, mode, compiler = key.rsplit('/', 2)
    backend = compiler.partition('.')[2]
    return (f'{workload}/{mode}/{backend}' if backend else f'{workload}/{mode}'), backend


def platform_result(reports: list[Report], where: Path, build: dict) -> dict:
    """The file `publish` takes: the reports' results by `workload/mode[/backend]`, each saying which code
    generator built it (null for a check, which generates no code), with the host and jaic blocks. `build` names
    the `jaic` timed: `{'release': tag}` or `{'commit': sha}`. A build that
    another code generator wrote than the one asked for (a fallback) is not a result of the one asked for: it is
    listed under `fallbacks` with the code generator that wrote it, and under `fallback_reasons` with why."""
    subject = next((s for report in reports for s in report.subjects.values()), {})
    results, fallbacks, reasons = {}, {}, {}
    for report in reports:
        for key, result in report.results.items():
            name, backend = result_key(key)
            used = result.info.get('backend_used') or backend
            if used != backend:
                fallbacks[name] = used
                if result.info.get('fallback_reason'):
                    reasons[name] = scrub(result.info['fallback_reason'])
                continue
            results[name] = {**entry(result), 'backend': backend or None}
    settings = reports[0].settings if reports else {}
    data = {'format': FORMAT, 'platform': platform_name(), 'date': reports[0].date if reports else None,
            'jaic': {**build, 'version': scrub(subject.get('version') or '') or None},
            'host': probe(where),
            'settings': {'repeat': settings.get('repeat'), 'warmup': settings.get('warmup')},
            'results': dict(sorted(results.items(), key=lambda item: order_of(item[0])))}
    if fallbacks:
        data['fallbacks'] = dict(sorted(fallbacks.items(), key=lambda item: order_of(item[0])))
    if reasons:
        data['fallback_reasons'] = dict(sorted(reasons.items(), key=lambda item: order_of(item[0])))
    assert_private(data)
    return data


# ----------------------------------------------------------------------------------------- command

def add_arguments(parser: argparse.ArgumentParser) -> None:
    which = parser.add_mutually_exclusive_group()
    which.add_argument('--release', default=None, help='the release to time, such as v0.45.0 (default: the latest)')
    which.add_argument('--jaic', type=Path, default=None,
                       help='time this jaic, built from this checkout in the release profile (normally '
                            'target/release/jaic); recorded by the commit, so the tree must be clean')
    parser.add_argument('--out', type=Path, default=None,
                        help='the result file (default: <output folder>/bench/wiki-<platform>.json)')
    parser.add_argument('--repeat', type=int, default=5, help='timed runs per result (the median is recorded)')
    parser.add_argument('--warmup', type=int, default=1, help='untimed runs first')
    parser.add_argument('--only', default='', help='comma-separated substrings of workload/mode keys (for a quick check)')
    parser.add_argument('--backends', default='',
                        help='comma-separated code generators to time builds and runs with (default: every one '
                             'the build supports)')
    parser.add_argument('--timeout', type=float, default=900, help='seconds before a single run is killed')
    parser.add_argument('--no-sandbox', action='store_true',
                        help='run without the benchmark sandbox (refused when a corpus program is selected)')
    parser.add_argument('--list', action='store_true', help='print the benchmark set and exit')


def selected(only: str) -> list[str]:
    """The compile harness keys (`workload/mode`) that `--only` keeps; all of them when it is empty."""
    terms = [t for t in only.split(',') if t]
    return [key for key in harness_keys() if not terms or any(t in key for t in terms)]


def corpus_programs(keys: list[str]) -> list[str]:
    """The programs among `keys` that come from the corpus (untrusted code that must run sandboxed)."""
    return sorted({key.split('/')[0] for key in keys if BY_NAME[key.split('/')[0]].project})


def check_sandbox(keys: list[str], no_sandbox: bool) -> None:
    """Corpus programs run only in the sandbox: refuse `--no-sandbox` for them, and say what to install when this
    machine cannot sandbox."""
    corpus = corpus_programs(keys)
    if not corpus:
        return
    if no_sandbox:
        raise ValueError('--no-sandbox is refused: ' + ', '.join(corpus) + ' come from the corpus, which is '
                         'untrusted and runs only in the sandbox (select other rows with --only to run without it)')
    why = Sandbox.available()
    if why:
        raise ValueError(f'cannot sandbox the corpus programs: {why}; install it (Linux: bubblewrap)')


def compile_arguments(args: argparse.Namespace, scratch: Path, compiler: Path, name: str, keys: list[str],
                      mode: str, backends: list[str]) -> argparse.Namespace:
    """The arguments `bench.py compile` would parse for one pass over `keys` in `mode`, writing into `scratch`.
    A pass with `backends` times every compiler once per code generator; a check pass has none."""
    parser = argparse.ArgumentParser()
    cmd_compile.add_arguments(parser)
    argv = ['--only', ','.join(keys), '--modes', mode, '--repeat', str(args.repeat), '--warmup', str(args.warmup),
            '--timeout', str(args.timeout), '--out', str(scratch / f'{name}.json'),
            '--markdown', str(scratch / f'{name}.md'), '--compiler', f'jaic={compiler}', '--build-once']
    if backends:
        argv += ['--backends', ','.join(backends)]
    if args.no_sandbox:
        argv.append('--no-sandbox')
    return parser.parse_args(argv)


def backend_plan(compiler: Path, wanted: str) -> dict[str, list[str]]:
    """The code generators to time per build mode: those the build supports, narrowed to `wanted` (comma-separated)."""
    found = wiki_backends.supported(compiler)
    names = [n for n in wanted.split(',') if n]
    unknown = [n for n in names if not any(n in modes for modes in found.values())]
    if unknown:
        raise ValueError(f"this jaic has no code generator {', '.join(unknown)}; it has "
                         + ', '.join(sorted({n for modes in found.values() for n in modes})))
    return {mode: [n for n in modes if not names or n in names] for mode, modes in found.items()}


def passes(keys: list[str], plan: dict[str, list[str]]) -> list[tuple[str, str, list[str], list[str]]]:
    """What to run: (name, mode, harness keys, code generators) for the check pass and a pass per build mode that
    has keys and a code generator."""
    found = []
    for mode, backends in (('check', []), *plan.items()):
        of_mode = [key for key in keys if key.endswith('/' + mode)]
        if of_mode and (backends or mode == 'check'):
            found.append((mode, mode, of_mode, backends))
    return found


def checkout_build(path: Path) -> tuple[Path, str]:
    """The `jaic` at `path`, built from this checkout, and the commit it was built from.

    Refuses a tree with uncommitted changes to tracked files, because the commit would not describe the build.
    """
    if not path.is_file():
        raise ValueError(f'{path.name} is not a built jaic; build it first with `just build`')

    def git(*argv: str) -> str:
        done = subprocess.run(['git', *argv], cwd=ROOT, capture_output=True, text=True, encoding='utf-8')
        if done.returncode:
            raise ValueError(f"git {' '.join(argv)} failed: {done.stderr.strip()}")
        return done.stdout.strip()

    if git('status', '--porcelain', '--untracked-files=no'):
        raise ValueError('this checkout has uncommitted changes, so the commit would not describe the jaic timed; '
                         'commit or stash them, rebuild and record again')
    return path.resolve(), git('rev-parse', 'HEAD')


def run(args: argparse.Namespace) -> int:
    if args.list:
        for key in KEYS:
            print(key)
        return 0
    keys = selected(args.only)
    if not keys:
        raise ValueError('--only matches nothing in the benchmark set (see --list)')
    check_sandbox(keys, args.no_sandbox)
    out = args.out or output_dir('bench', f'wiki-{platform_name()}.json')
    if args.jaic:
        compiler, commit = checkout_build(args.jaic)
        build = {'commit': commit}
        # A build from the checkout uses the checkout's standard library and the native libraries built for it.
        natives = shared_output_dir('native-libs', platform_name())
        if not natives.is_dir():
            raise ValueError(f'{natives.name} native libraries are not built; run `just build`')
        os.environ['JAIC_STDLIB'] = str(ROOT / 'stdlib')
    else:
        release = args.release or wiki_release.latest()
        compiler = wiki_release.jaic(release, platform_name())
        build = {'release': release}
        # The release uses the standard library and native libraries shipped beside it, not the checkout's.
        natives = compiler.parent / 'native-libs' / platform_name()
        os.environ.pop('JAIC_STDLIB', None)
    # The corpus programs link the same native libraries.
    os.environ['JAIC_NATIVE_LIBS'] = str(natives)
    plan = backend_plan(compiler, args.backends)
    print('code generators: ' + '; '.join(f"{mode} {', '.join(names) or 'none'}" for mode, names in plan.items()),
          file=sys.stderr)
    reports = []
    with tempfile.TemporaryDirectory(prefix='bench-wiki-') as scratch_name:
        scratch = Path(scratch_name)
        status = 0
        for name, mode, of_mode, backends in passes(keys, plan):
            with contextlib.redirect_stdout(io.StringIO()):  # the compile summary; progress goes to stderr
                status = cmd_compile.run(compile_arguments(args, scratch, compiler, name, of_mode, mode, backends)) or status
            reports.append(load_report(scratch / f'{name}.json'))
    data = platform_result(reports, Path(tempfile.gettempdir()), build)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(data, indent=2) + '\n', encoding='utf-8')
    failed = [key for key, value in data['results'].items() if value['status'] != 'ok']
    print(f'wrote {out}', file=sys.stderr)
    if failed:
        print('not recorded: ' + ', '.join(failed), file=sys.stderr)
    for key, used in data.get('fallbacks', {}).items():
        reason = data.get('fallback_reasons', {}).get(key)
        print(f'not recorded: {key} was written by {used}' + (f' ({reason})' if reason else ''), file=sys.stderr)
    return 1 if failed else status
