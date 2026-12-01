#!/usr/bin/env python3
"""The `just lockdown`, `just locked` and `just compare` recipes: lock a compiler's folder, build and run
one program with the locked compiler, and compare the locked compiler (A) with jaic (B).

    workflow.py setup FOLDER [--bin BIN] [--account _name] [--move]
    workflow.py unlock FOLDER [--account _name]
    workflow.py status
    workflow.py run FILE [--read PATH[,PATH...]] [--timeout S] [-- PROGRAM-ARGS...]
    workflow.py compare SET... [--mode M] [--jobs N] [--b BIN] [--out DIR] [--timeout S]

`setup` and `unlock` call `lockdown.py` through sudo (on Windows they need an elevated prompt). The other
commands find the locked compiler themselves: `LOCKED_COMPILER` when set, otherwise the first launcher of
the only locked folder. See docs/tools/lockdown.md.
"""
from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent), str(HERE.parent / 'differential')]

from bench.sandbox import LOCKDOWN_ROOT, scratch_folder  # noqa: E402
from toolkit.repo import ROOT, cargo_binary  # noqa: E402

UNIX_LAUNCHERS = Path('/usr/local/libexec/lockdown')


def die(message: str) -> None:
    sys.exit(f'lockdown: {message}')


def launchers(platform: str = sys.platform, unix_root: Path = UNIX_LAUNCHERS,
              windows_root: Path = LOCKDOWN_ROOT) -> dict[str, list[Path]]:
    """Every installed launcher, by account."""
    found: dict[str, list[Path]] = {}
    if platform == 'win32':
        folders = [(d.name, d / 'launchers') for d in sorted(windows_root.glob('*')) if d.is_dir()]
    else:
        folders = [(d.name, d) for d in sorted(unix_root.glob('*')) if d.is_dir()]
    for account, folder in folders:
        names = sorted(p for p in folder.glob('*') if p.is_file() and (platform != 'win32' or p.suffix.lower() == '.exe'))
        if names:
            found[account] = names
    return found


def locked_compiler(env: dict[str, str] | None = None, installed: dict[str, list[Path]] | None = None) -> Path:
    """`LOCKED_COMPILER`, or the first launcher (by name) of the only locked folder."""
    env = os.environ if env is None else env
    if env.get('LOCKED_COMPILER'):
        return Path(env['LOCKED_COMPILER'])
    installed = launchers() if installed is None else installed
    if not installed:
        die('nothing is locked; run `just lockdown setup FOLDER` first')
    if len(installed) > 1:
        listing = ', '.join(str(p) for paths in installed.values() for p in paths)
        die(f'several folders are locked; set LOCKED_COMPILER to one of: {listing}')
    return next(iter(installed.values()))[0]


def lockdown_command(action: str, folder: str | None, bin_folder: str | None, account: str | None, move: bool,
                     platform: str = sys.platform, is_root: bool | None = None) -> list[str]:
    """The `lockdown.py` command line for setup, unlock and status, with sudo where it needs root."""
    command = [sys.executable, str(HERE / 'lockdown.py'), {'setup': 'lock'}.get(action, action)]
    if action != 'status':
        if not folder:
            die(f'{action} needs a FOLDER')
        command.append(str(Path(folder).expanduser().resolve()))
    if action == 'setup' and bin_folder:
        command += ['--bin', bin_folder]
    if action == 'setup' and move:
        command.append('--move')
    if account:
        command += ['--account', account]
    if action == 'status' or platform == 'win32':
        return command
    if is_root is None:
        is_root = os.geteuid() == 0
    return command if is_root else ['sudo', *command]


def split_reads(text: str) -> list[Path]:
    return [Path(p).expanduser().resolve() for p in text.split(',') if p.strip()]


def run_file(file: Path, program_args: list[str], reads: list[Path], compiler: Path, timeout: float,
             mode: str = 'run', label: str = 'A') -> int:
    """Compile FILE with `compiler` in `mode` and, for a build mode, run what it built, both sandboxed. Output goes
    straight to the terminal, so the tools keep their colours and nothing is cut short."""
    from compare_compilers import MODES, Settings, make_side, prepare, run_command
    from compare_core import Program
    from bench.cmd_compile import install_reads
    from bench.dialects import Request

    source = file.expanduser().resolve()
    if not source.is_file():
        die(f'{file}: no such file')
    side = make_side(label, str(compiler), mode, '')
    scratch = scratch_folder('locked-', [compiler])
    settings = Settings(scratch, timeout, sandbox=True)
    workdir = scratch / 'work'
    entry = prepare(Program(source.stem, source.read_text(errors='replace'), (), source.parent, source.name), workdir)
    build_scratch = scratch / 'build'
    build_scratch.mkdir()
    request = Request(entry, workdir, MODES[mode], (), build_scratch)
    invocation = side.compiler.dialect.invocation(side.compiler.path, request)
    reads = [source.parent, workdir, build_scratch, *reads]
    writes = [workdir, build_scratch]
    terminal = sys.stdout.buffer
    sys.stdout.flush()
    try:
        build = run_command(invocation.command, invocation.cwd, build_scratch, [*reads, *install_reads(side.compiler)],
                            writes, settings, output=terminal)
        if invocation.executable is None:
            print(f'exit status {build.returncode}{" (timed out)" if build.timed_out else ""}', file=sys.stderr)
            return build.returncode
        if build.timed_out or build.returncode != 0 or not invocation.executable.exists():
            print(f'build failed (exit status {build.returncode}{", timed out" if build.timed_out else ""})', file=sys.stderr)
            return build.returncode or 1
        ran = run_command([str(invocation.executable), *program_args], workdir, build_scratch, reads, writes, settings,
                          output=terminal)
        print(f'exit status {ran.returncode}{" (timed out)" if ran.timed_out else ""}', file=sys.stderr)
        return ran.returncode
    finally:
        shutil.rmtree(scratch, ignore_errors=True)


def compare_arguments(sets: list[str], compiler: Path, jaic: Path, out: Path, mode: str, jobs: int, timeout: float,
                      expected: Path | None) -> list[str]:
    """The compare_compilers.py arguments: A is the locked compiler, B jaic, every compile and run sandboxed."""
    argv = ['--a', str(compiler), '--b', str(jaic), '--mode', mode, '--sandbox', '--jobs', str(jobs),
            '--timeout', str(timeout), '--out', str(out)]
    if expected is not None and expected.is_file():
        argv += ['--expected', str(expected)]
    return [*argv, *sets]


def default_out() -> Path:
    """A folder the locked compiler's account can write: under /private/tmp (or /tmp) on macOS and Linux."""
    base = Path(tempfile.gettempdir()) if sys.platform == 'win32' else Path('/private/tmp' if sys.platform == 'darwin' else '/tmp')
    return base / f'compare-{os.environ.get("USER") or os.environ.get("USERNAME") or "user"}'


def outcome_text(side: dict) -> list[str]:
    """One side of a compare_compilers record as the lines it printed: stdout, then stderr, then its exit status, as the
    run above showed them. Paths are `FILE` and colour is gone, so the two sides compare line by line. A compile that
    failed keeps no stderr, only its first error, which stands in for it."""
    stderr = side.get('stderr', '').splitlines() or ([side['error']] if side['error'] else [])
    status = '' if side['status'] in ('ok', 'runtime') else f' ({side["status"]})'
    return [*side['stdout'].splitlines(), *stderr, f'exit status {side["exit"]}{status}']


def outcome_diff(results: Path, colour: bool) -> str:
    """For every program in a compare_compilers results.json, its verdict and a unified diff from A's outcome to B's."""
    import difflib

    paint = (lambda code, text: f'\x1b[{code}m{text}\x1b[0m') if colour else (lambda code, text: text)
    styles = {'+': '32', '-': '31', '@': '36'}
    lines = []
    for record in json.loads(results.read_text()).get('records', []):
        lines.append(paint('1', f'== {record["name"]}: {record["verdict"]}'))
        diff = list(difflib.unified_diff(outcome_text(record['a']), outcome_text(record['b']), 'A', 'B', lineterm=''))
        if not diff:
            lines.append('A and B match')
        for line in diff:
            lines.append(paint(styles[line[0]], line) if line[:1] in styles else line)
    return '\n'.join(lines)


def heading(text: str) -> str:
    return f'\x1b[1m{text}\x1b[0m' if sys.stdout.isatty() else text


def compare(args: argparse.Namespace) -> int:
    import compare_compilers

    compiler = locked_compiler()
    jaic = Path(args.b) if args.b else cargo_binary('jaic', 'release')
    if not args.b:
        if subprocess.run(['cargo', 'build', '--release', '--locked', '-p', 'jaic-cli', '-j', str(args.jobs)],
                          cwd=ROOT).returncode:
            return 1
        # A jaic in the cargo target folder has no stdlib beside it.
        os.environ.setdefault('JAIC_STDLIB', str(ROOT / 'stdlib'))
    files = [Path(s) for s in args.sets if Path(s).is_file()]
    single = len(files) == len(args.sets) == 1
    if single:
        for label, binary in (('A', compiler), ('B', jaic)):
            print(heading(f'== {label}: {binary}'), flush=True)
            run_file(files[0], [], [], binary, args.timeout, args.mode, label)
            print()
    # The differences the generated and grid programs are known to show; a local file, not tracked.
    expected = ROOT / 'tests' / 'compiler' / 'divergences' / 'expected.json'
    out = Path(args.out) if args.out else default_out()
    status = compare_compilers.main(compare_arguments(args.sets, compiler, jaic, out, args.mode, args.jobs, args.timeout,
                                                      expected))
    if single and (out / 'results.json').exists():
        print(outcome_diff(out / 'results.json', sys.stdout.isatty()))
    return status


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    commands = parser.add_subparsers(dest='command', required=True)
    for name in ('setup', 'unlock', 'status'):
        command = commands.add_parser(name)
        command.add_argument('folder', nargs='?')
        command.add_argument('--account', default='')
        command.add_argument('--bin', default='')
        command.add_argument('--move', action='store_true')
    run = commands.add_parser('run')
    run.add_argument('file', type=Path)
    run.add_argument('--read', default='', help='more paths the compiler and the program may read, comma-separated')
    run.add_argument('--timeout', type=float, default=120)
    run.add_argument('rest', nargs='*', help='arguments for the program (after --)')
    cmp = commands.add_parser('compare')
    cmp.add_argument('sets', nargs='+')
    cmp.add_argument('--mode', default='run', choices=('check', 'interp', 'run', 'run-opt'))
    cmp.add_argument('--jobs', type=int, default=3)
    cmp.add_argument('--timeout', type=float, default=120)
    cmp.add_argument('--b', default='', help='compiler B (default: a fresh release jaic)')
    cmp.add_argument('--out', default='', help='output folder (default: a shared folder under /private/tmp or /tmp)')
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    if args.command in ('setup', 'unlock', 'status'):
        if sys.platform == 'win32' and args.command != 'status' and not __import__('winlock').is_admin():
            die(f'{args.command} changes system accounts and permissions; run it from an elevated prompt')
        command = lockdown_command(args.command, args.folder, args.bin or None, args.account or None, args.move)
        status = subprocess.run(command).returncode
        if status == 0 and args.command == 'setup' and len(installed := launchers()) == 1:
            print(f'locked compiler: {locked_compiler(installed=installed)}')
        return status
    if args.command == 'run':
        return run_file(args.file, args.rest, split_reads(args.read), locked_compiler(), args.timeout)
    return compare(args)


if __name__ == '__main__':
    sys.exit(main())
