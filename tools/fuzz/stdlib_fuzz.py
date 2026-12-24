#!/usr/bin/env python3
"""Fuzzes the exported procedures of stdlib modules with arguments generated from their types.

    python3 tools/fuzz/stdlib_fuzz.py String Unicode Base64 --jaic target/release/jaic

For each module: `discover.jai` (a metaprogram) lists the exported procedures and prints a harness
that calls them with `Fuzz.gen` values; the harness runs under `jaic -interp`; a crash is attributed
to the `CASE <proc> <seed> <max_len>` line printed before it, minimized by lowering the length bound,
and written to `fuzz/regressions/stdlib/` unless the module's `known` list says it is an expected
precondition. Everything runs in the bench sandbox (no network, writes only to the scratch folder).
See tools/fuzz/check_targets.py.
"""
from __future__ import annotations

import argparse
import contextlib
import fnmatch
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass, field
from pathlib import Path
sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit import llvm
from toolkit.cli import add_jaic_argument
from toolkit.host import brew_prefix
from toolkit.repo import ROOT

from bench.sandbox import Sandbox, environment
LLVM_READS = [*llvm.prefixes(), *([brew_prefix() / 'opt/llvm'] if brew_prefix() else [])]  # clang and the libFuzzer archive
MAX_RESTARTS = 40
MAX_AUTO_DENY = 40
LENGTH_BOUNDS = [0, 1, 2, 4, 8, 16, 32, 64, 128]


@dataclass
class Finding:
    module: str
    proc: str
    seed: int
    max_len: int
    signature: str
    known: bool = False
    stderr: str = ''
    input: str = ''


@dataclass
class Report:
    module: str
    error: str = ''
    skipped: list[str] = field(default_factory=list)
    procs: list[str] = field(default_factory=list)
    calls: int = 0
    findings: list[Finding] = field(default_factory=list)
    coverage: str = ''


class HarnessError(Exception):
    def __init__(self, message: str, stderr: str):
        super().__init__(message)
        self.stderr = stderr

    def proc(self, harness: Path) -> str | None:
        """The procedure whose generated call the compiler rejected, from the error's line number."""
        match = re.search(rf'{re.escape(harness.name)}:(\d+):', self.stderr)
        if not match:
            return None
        lines = harness.read_text(encoding="utf-8").splitlines()
        for line in lines[int(match.group(1)) - 1:int(match.group(1)) + 1]:
            call = re.search(r'Target\.(\w+)\(', line)
            if call:
                return call.group(1)
        return None


class Runner:
    def __init__(self, args: argparse.Namespace):
        self.args = args
        self.jaic = Path(args.jaic).resolve()
        self.stdlib = Path(args.stdlib).resolve()
        self.scratch = Path(args.scratch).resolve() if args.scratch else Path(tempfile.mkdtemp(prefix='stdlib-fuzz-'))
        self.scratch.mkdir(parents=True, exist_ok=True)
        self.sandbox = None
        if not args.no_sandbox:
            why = Sandbox.available()
            if why:
                raise SystemExit(f'stdlib_fuzz: cannot sandbox the fuzzed code ({why}). On Ubuntu: `sudo apt-get install bubblewrap` '
                                 'and `sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0`; `--no-sandbox` runs it unconfined.')
            writes = [self.scratch, Path(args.corpus).resolve(), Path(args.artifacts).resolve()]
            # bwrap can only mount folders that exist.
            for folder in writes:
                folder.mkdir(parents=True, exist_ok=True)
            self.sandbox = Sandbox(reads=[ROOT, self.stdlib, self.jaic.parent, *LLVM_READS], writes=writes)
        self.env = environment(self.scratch) if self.sandbox else None
        self.config = load_config()

    def run(self, command: list[str], timeout: float) -> tuple[int | None, str, str]:
        """Exit code (None on timeout), stdout, stderr."""
        if self.sandbox:
            command = self.sandbox.wrap(command)
        try:
            done = subprocess.run(command, capture_output=True, timeout=timeout, cwd=self.scratch, env=self.env)
        except subprocess.TimeoutExpired as expired:
            return None, (expired.stdout or b'').decode('utf-8', 'replace'), (expired.stderr or b'').decode('utf-8', 'replace')
        return done.returncode, done.stdout.decode('utf-8', 'replace'), done.stderr.decode('utf-8', 'replace')

    def jaic_command(self, mode: str, source: Path, tail: list[str] | None = None) -> list[str]:
        command = [str(self.jaic), mode, str(source), '-import_dir', str(self.stdlib)]
        return command + (['--'] + tail if tail else [])

    def discover(self, module: str, settings: dict) -> tuple[Path | None, list[str]]:
        """Compile the discovery metaprogram for `module`; returns the harness path and the SKIP lines."""
        def lines(key: str) -> str:
            return '\n'.join(settings.get(key, []))

        arity = '\n'.join(f'{k}={v}' for k, v in settings.get('arity', {}).items())
        hooks = settings.get('hooks')
        hooks_path = (ROOT / 'fuzz/stdlib' / hooks).resolve().as_posix() if hooks else ''
        absent: set[str] = set()  # exports gated on the platform (`#if CPU == .X64 name :: ...`) that this host lacks
        wrapper = self.scratch / f'discover-{file_stem(module)}.jai'

        def write_wrapper():
            wrapper.write_text('\n'.join([
                f'MODULE :: "{module}";',
                f'PARAMETERS :: #string END\n{settings.get("parameters", "")}\nEND;',
                f'NAMES :: #string END\n{chr(10).join(n for n in module_names(module) if n not in absent)}\nEND;',
                f'DENY :: #string END\n{lines("deny")}\nEND;',
                f'POINTERS :: #string END\n{lines("pointers")}\nEND;',
                f'NULLABLE :: #string END\n{lines("nullable")}\nEND;',
                f'ARITY :: #string END\n{arity}\nEND;',
                f'HOOKS :: "{hooks_path}";',
                f'#load "{(ROOT / "fuzz/stdlib/discover.jai").as_posix()}";',
                'main :: () {}',
                '',
            ]), encoding="utf-8")
        write_wrapper()
        for _ in range(MAX_AUTO_DENY):
            code, out, err = self.run(self.jaic_command('-check', wrapper), timeout=120)
            missing = set(re.findall(r'has no exported member `(\w+)`', err)) - absent
            if code == 0 or not missing:
                break
            absent |= missing
            write_wrapper()
        if code != 0 or 'HARNESS BEGIN' not in out:
            print(f'discovery for {module} failed:\n{err or out}', file=sys.stderr)
            return None, []
        skipped = [line[5:] for line in out.splitlines() if line.startswith('SKIP ')]
        body = out.split('HARNESS BEGIN\n', 1)[1].split('HARNESS END', 1)[0]
        harness = self.scratch / f'harness-{file_stem(module)}.jai'
        harness.write_text('ENGINE_BUILD :: false;\n' + body, encoding='utf-8')
        return harness, skipped

    def build(self, module: str, settings: dict) -> tuple[Path | None, list[str], list[str]]:
        """Harness path, its case names and the skipped procedures, dropping any the compiler rejects."""
        settings = {**settings, 'deny': list(settings.get('deny', []))}
        denied: list[str] = []
        for _ in range(MAX_AUTO_DENY):
            harness, skipped = self.discover(module, settings)
            if harness is None:
                return None, [], []
            try:
                return harness, self.list_procs(harness), skipped + denied
            except HarnessError as error:
                # A signature the type info cannot tell apart (variadic, constant parameter): drop the
                # procedure whose call failed to compile and try again.
                proc = error.proc(harness)
                if proc is None:
                    print(error, file=sys.stderr)
                    return None, [], []
                settings['deny'].append(proc)
                denied.append(f'{proc} does not compile when called with generated arguments')
        return None, [], []

    def run_harness(self, harness: Path, proc: str, seed: int, count: int, max_len: int):
        tail = ['--only', proc, '--seed', str(seed), '--count', str(count), '--max-len', str(max_len)]
        return self.run(self.jaic_command('-interp', harness, tail), timeout=self.args.timeout)

    def list_procs(self, harness: Path) -> list[str]:
        code, out, err = self.run(self.jaic_command('-interp', harness, ['--list']), timeout=120)
        if code != 0:
            raise HarnessError(f'cannot list {harness}:\n{err}', err)
        return [line for line in out.splitlines() if line]


def parse_config(text: str) -> dict:
    """`text` as JSON, refusing a key given twice in one object (`json.loads` would keep only the last)."""

    def unique(pairs):
        keys = [key for key, _ in pairs]
        repeated = sorted({key for key in keys if keys.count(key) > 1})
        if repeated:
            raise ValueError(f'targets.json repeats {", ".join(repeated)}')
        return dict(pairs)

    return json.loads(text, object_pairs_hook=unique)


def load_config() -> dict:
    """The per-module overrides of fuzz/stdlib/targets.json."""
    return parse_config((ROOT / 'fuzz/stdlib/targets.json').read_text(encoding='utf-8'))


def discover_modules(stdlib: Path | None = None) -> list[str]:
    """Every module under stdlib/: a folder with a `module.jai`, outside tests and benches, as its path from stdlib/."""
    stdlib = stdlib or ROOT / 'stdlib'
    found = []
    for path in sorted(stdlib.rglob('module.jai')):
        relative = path.parent.relative_to(stdlib)
        if any(part in ('tests', 'benches', 'bench') for part in relative.parts):
            continue
        found.append(relative.as_posix())
    return found


def settings_for(config: dict, module: str) -> dict:
    """The overrides for `module`: an entry named for it, else the first glob entry (`internal/*`) that matches; no entry means defaults."""
    if module in config:
        return config[module]
    for key, settings in config.items():
        if any(c in key for c in '*?[') and fnmatch.fnmatchcase(module, key):
            return settings
    return {}


def skip_reason(config: dict, module: str) -> str:
    """Why `module` is not fuzzed, or an empty string when it is."""
    return settings_for(config, module).get('skip', '')


def fuzzed_modules(config: dict, stdlib: Path | None = None) -> list[str]:
    return [m for m in discover_modules(stdlib) if not skip_reason(config, m)]


def matrix(config: dict, per_job: int = 10) -> dict:
    """The nightly workflow's matrix: the fuzzed modules in groups of `per_job`."""
    modules = fuzzed_modules(config)
    groups = [modules[i:i + per_job] for i in range(0, len(modules), per_job)]
    return {'include': [{'name': f'{n}', 'modules': ' '.join(g)} for n, g in enumerate(groups, 1)]}


def file_stem(module: str) -> str:
    """A module path as one file name: `Extensions/Postgres` becomes `Extensions-Postgres`."""
    return module.replace('/', '-')


def module_files(module: str) -> list[Path]:
    """The module's own source files: `module.jai` first, then the others, leaving out tests, benches and nested modules."""
    folder = ROOT / 'stdlib' / module
    files = []
    for path in sorted(folder.rglob('*.jai')):
        parts = path.relative_to(folder).parts
        if any(part in ('tests', 'benches', 'bench') for part in parts[:-1]):
            continue
        if any((folder.joinpath(*parts[:i + 1]) / 'module.jai').is_file() for i in range(len(parts) - 1)):
            continue
        files.append(path)
    files.sort(key=lambda p: p.name != 'module.jai')
    return files


def module_names(module: str) -> list[str]:
    """Constant names declared at the top of the module's files in their export scope; the driver drops any the compiler says the module does not export."""
    names: list[str] = []
    for path in module_files(module):
        exported = True
        for line in path.read_text(encoding="utf-8").splitlines():
            if line.startswith(('#scope_file', '#scope_module')):
                exported = False
            elif line.startswith('#scope_export'):
                exported = True
            if not exported:
                continue
            match = re.match(r'(?:#if [^{;]*?\s)?([A-Za-z_]\w*)\s*::', line)
            if match and match.group(1) not in names:
                names.append(match.group(1))
    return names


def signature_of(code: int | None, stderr: str) -> str:
    if code is None:
        return 'timeout'
    for line in stderr.splitlines():
        if 'error:' in line:
            where, _, message = line.partition('error: ')
            location = '/'.join(where.split('/')[-1:]).rstrip(': ')
            location = re.sub(r':\d+$', lambda m: m.group(0), location)
            return re.sub(r'\d{3,}', 'N', f'{location}: {message}'.strip())
    return f'exit {code}'


def last_case(stdout: str) -> tuple[str, int, int] | None:
    for line in reversed(stdout.splitlines()):
        if line.startswith('CASE '):
            _, name, seed, max_len = line.split(' ')
            return name, int(seed), int(max_len)
    return None


def is_known(settings: dict, proc: str, signature: str) -> bool:
    short = proc.split('.', 1)[-1]
    return any(text in signature for text in settings.get('known', {}).get(short, []))


@contextlib.contextmanager
def own_home(runner: Runner, module: str):
    """Points the user's folders at a new one while `module`'s harness runs, and removes it after: a module that saves
    files (`Extensions/Storage`) writes there, not among the user's own."""
    home = Path(tempfile.mkdtemp(prefix=f'home-{file_stem(module)}-', dir=runner.scratch))
    before = runner.env
    config = str(home / 'config')
    runner.env = {**(os.environ if before is None else before), 'HOME': str(home), 'XDG_CONFIG_HOME': config, 'APPDATA': config}
    try:
        yield
    finally:
        runner.env = before
        shutil.rmtree(home, ignore_errors=True)


def fuzz_module(runner: Runner, module: str) -> Report:
    args = runner.args
    settings = settings_for(runner.config, module)
    report = Report(module)
    harness, report.procs, report.skipped = runner.build(module, settings)
    if harness is None:
        report.error = 'the harness does not build'
        return report
    seen: set[tuple[str, str]] = set()

    for proc in report.procs:
        if args.only and not proc.endswith(args.only):
            continue
        seed, remaining, restarts = args.seed, args.count, 0
        while remaining > 0 and restarts <= MAX_RESTARTS:
            code, out, err = runner.run_harness(harness, proc, seed, remaining, args.max_len)
            if code == 0 and 'DONE ' in out:
                report.calls += remaining
                break
            case = last_case(out)
            if case is None:
                print(f'{proc}: died before its first case (exit {code}):\n{err}', file=sys.stderr)
                break
            _, crash_seed, _ = case
            report.calls += crash_seed - seed + 1
            signature = signature_of(code, err)
            if (proc, signature) not in seen:
                seen.add((proc, signature))
                finding = minimize(runner, harness, module, proc, crash_seed, args.max_len, signature)
                finding.known = is_known(settings, proc, signature)
                finding.stderr = err
                report.findings.append(finding)
            remaining -= crash_seed - seed + 1
            seed = crash_seed + 1
            restarts += 1
    return report


def minimize(runner: Runner, harness: Path, module: str, proc: str, seed: int, max_len: int, signature: str) -> Finding:
    """The smallest length bound that still fails with the same signature at this seed."""
    best = max_len
    for bound in LENGTH_BOUNDS:
        if bound >= max_len:
            break
        code, _, err = runner.run_harness(harness, proc, seed, 1, bound)
        if (code != 0) and signature_of(code, err) == signature:
            best = bound
            break
    return Finding(module, proc, seed, best, signature)


def engine_signature(stderr: str) -> str:
    """One line naming a native crash: a Jai runtime error, an ASan report or a libFuzzer stop."""
    for line in stderr.splitlines():
        if 'error:' in line and 'runtime error' in line:
            return signature_of(1, line)
        if 'ERROR: AddressSanitizer' in line:
            kind = re.sub(r'on (unknown )?address 0x[0-9a-f]+.*', '', line.split('ERROR: AddressSanitizer: ', 1)[-1])
            frame = re.search(r'#0 0x[0-9a-f]+ in (\S+?)(?:\.\d+)? (\S+)', stderr)
            return f'AddressSanitizer: {kind.strip()} in {frame.group(1)} {frame.group(2)}' if frame else 'AddressSanitizer: ' + kind.strip()
        if 'timeout after' in line or 'ERROR: libFuzzer: timeout' in line:
            return 'timeout'
        if 'ERROR: libFuzzer: out-of-memory' in line:
            return 'out-of-memory'
        if 'ERROR: libFuzzer: fuzz target exited' in line:
            return 'fuzz target exited'
        found = re.match(r'(\S+)\.jai:(\d+): (assertion failed.*)', line.strip().rsplit('/', 1)[-1])
        if found:
            return f'{found.group(1)}.jai:{found.group(2)}: {found.group(3)}'.strip()
    return 'unknown crash'


def engine_errors(log: str) -> list[str]:
    """The lines of a libFuzzer log that report a stop: errors, runtime errors, sanitizer summaries,
    exits, the stack frames of a sanitizer report (what shows which code died) and the sizes of an
    out-of-memory report's memory profile (which of its stacks holds the memory).

    >>> engine_errors('#1: cov: 1\\n512 byte(s) (90%) in 2 allocation(s)\\n')
    ['512 byte(s) (90%) in 2 allocation(s)']
    """
    keys = ('ERROR:', 'runtime error', 'SUMMARY:', 'exiting', 'ALARM', 'deadly signal')
    frame = re.compile(r'^\s*#\d+ 0x[0-9a-f]+ ')
    size = re.compile(r'^(Live Heap Allocations: |\d+ byte\(s\) \(\d+%\) in \d+ allocation\(s\))')
    kept = [line for line in log.splitlines() if frame.match(line) or size.match(line) or any(key in line for key in keys)]
    # A memory profile is up to eight stacks: the tail holds a whole one.
    return kept[-200:]


def build_engine(runner: Runner, module: str, harness: Path, opt: str) -> Path | None:
    """Compile the harness with coverage instrumentation and the libFuzzer engine, ASan on."""
    source = runner.scratch / f'engine-{file_stem(module)}.jai'
    source.write_text(harness.read_text(encoding="utf-8").replace('ENGINE_BUILD :: false;', 'ENGINE_BUILD :: true;', 1), encoding='utf-8')
    binary = runner.scratch / f'engine-{file_stem(module)}'
    command = runner.jaic_command(f'-{opt}', source) + ['-sanitize', 'address,fuzzer', '-exe', str(binary)]
    code, out, err = runner.run(command, timeout=600)
    if code != 0:
        print(f'engine build for {module} failed:\n{err or out}', file=sys.stderr)
        return None
    return binary


def engine_log(command: list[str], env: dict | None, cwd: Path, limit: int = 4 << 20) -> str:
    """Run the engine and return the last `limit` bytes of its stderr, where its statistics and any report are.

    A module that logs its bad inputs writes hundreds of megabytes. Held here they would raise this process's peak
    memory, which Linux hands on to every process it starts, and libFuzzer compares that peak with its own limit.
    """
    tail = b''
    with subprocess.Popen(command, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, env=env, cwd=cwd) as engine:
        while chunk := engine.stderr.read(1 << 16):
            tail += chunk
            if len(tail) > 2 * limit:
                tail = tail[-limit:]
    return tail[-limit:].decode('utf-8', 'replace')


def replay_artifact(command: list[str], env: dict, cwd: Path, timeout: float) -> tuple[int | None, str, str]:
    """Run the engine binary on one stored input: (exit code, stdout, stderr). The code is None when
    the replay does not end within `timeout` seconds; the output is what it printed until then."""
    try:
        done = subprocess.run(command, capture_output=True, env=env, cwd=cwd, timeout=timeout)
    except subprocess.TimeoutExpired as hung:
        return None, (hung.stdout or b'').decode('utf-8', 'replace'), (hung.stderr or b'').decode('utf-8', 'replace')
    return done.returncode, done.stdout.decode('utf-8', 'replace'), done.stderr.decode('utf-8', 'replace')


def engine_rounds(run, artifacts: Path, seconds: float, clock=time.monotonic, limit: int = 20) -> list[tuple[str, list[Path]]]:
    """Run the engine again after each crash until `seconds` are used: [(log, new artifacts)].

    `run(remaining)` runs the engine for `remaining` seconds and returns its log. A round that
    leaves no new artifact ended in time, so it is the last. libFuzzer's fork mode, which would
    carry on after a crash by itself, dies in its own parent process with the LLVM 23 runtime, so
    each crash ends a round here instead.
    """
    start = clock()
    rounds: list[tuple[str, list[Path]]] = []
    known = set(artifacts.iterdir())
    for _ in range(limit):
        remaining = int(seconds - (clock() - start))
        if remaining < 1:
            break
        log = run(remaining)
        found = sorted(set(artifacts.iterdir()) - known)
        known.update(found)
        rounds.append((log, found))
        if not found:
            break
    return rounds


def engine_module(runner: Runner, module: str) -> Report:
    """Coverage-guided run of one module: libFuzzer over the generated harness."""
    args = runner.args
    settings = settings_for(runner.config, module)
    report = Report(module)
    harness, report.procs, report.skipped = runner.build(module, settings)
    if harness is None:
        report.error = 'the harness does not build'
        return report
    if not report.procs:
        # An engine with no cases has nothing to pick: its first input divides by zero and the run
        # ends in "fuzz target exited". The skipped procedures are already in the report.
        return report
    binary = build_engine(runner, module, harness, args.opt)
    if binary is None:
        report.error = 'the engine build fails'
        return report
    corpus = Path(args.corpus) / module
    artifacts = Path(args.artifacts) / module
    corpus.mkdir(parents=True, exist_ok=True)
    artifacts.mkdir(parents=True, exist_ok=True)
    only = ['--only', f'{module}.{args.only}'] if args.only else []
    env = {**(runner.env or os.environ), 'ASAN_OPTIONS': 'detect_leaks=0:halt_on_error=1:abort_on_error=0:handle_abort=1'}
    def run_engine(remaining: int) -> str:
        flags = [f'-max_total_time={remaining}', f'-max_len={args.engine_max_len}', f'-timeout={int(args.timeout)}',
                 f'-artifact_prefix={artifacts}/', '-print_final_stats=1']
        command = [str(binary), str(corpus), *flags, *only]
        return engine_log(runner.sandbox.wrap(command) if runner.sandbox else command, env, runner.scratch)

    rounds = engine_rounds(run_engine, artifacts, args.time)
    log = '\n'.join(text for text, _ in rounds)
    stats = re.findall(r'stat::number_of_executed_units:\s+(\d+)', log)
    report.calls = sum(int(n) for n in stats)
    coverage = re.findall(r'cov: (\d+) ft: (\d+) corp: (\d+)', rounds[-1][0]) if rounds else []
    if coverage:
        report.coverage = f'{coverage[-1][0]} edges, {coverage[-1][2]} corpus entries'
    seen: set[str] = set()
    for crash in sorted(path for _, found in rounds for path in found):
        if not crash.name.startswith(('crash-', 'timeout-', 'oom-', 'leak-')):
            continue
        command = [str(binary), '--trace', *only, str(crash)]
        returncode, stdout, text = replay_artifact(runner.sandbox.wrap(command) if runner.sandbox else command,
                                                   env, runner.scratch, args.timeout + 30)
        cases = re.findall(r'^CASE (\S+)', stdout, re.M)
        proc = cases[-1] if cases else '?'
        signature = 'timeout' if returncode is None else engine_signature(text)
        if signature == 'unknown crash' and returncode == 0:
            # The engine died with the artifact's input (the empty one when no input was running)
            # and the input runs clean alone: what stopped the engine is in its own log.
            signature = 'artifact runs clean alone'
            text += '\n'.join(['', 'engine log:', *engine_errors(log)])
        if (proc, signature) in seen:
            continue
        seen.add((proc, signature))
        finding = Finding(module, proc, 0, args.engine_max_len, signature, stderr=text)
        finding.known = is_known(settings, proc, signature)
        finding.input = str(crash)
        report.findings.append(finding)
    return report


def write_regression(finding: Finding, directory: Path) -> Path:
    directory.mkdir(parents=True, exist_ok=True)
    name = re.sub(r'[^A-Za-z0-9_.-]', '_', f'{finding.proc}.{finding.seed}') + '.json'
    path = directory / name
    path.write_text(json.dumps({
        'module': finding.module, 'proc': finding.proc, 'seed': finding.seed, 'max_len': finding.max_len,
        'signature': finding.signature,
    }, indent=2) + '\n', encoding='utf-8')
    return path


def replay(runner: Runner, directory: Path) -> int:
    """Re-run every stored case; returns the number that still fail."""
    failures = 0
    harnesses: dict[str, Path | None] = {}
    for path in sorted(directory.glob('*.json')):
        case = json.loads(path.read_text(encoding="utf-8"))
        module = case['module']
        if module not in harnesses:
            harnesses[module], _, _ = runner.build(module, settings_for(runner.config, module))
        harness = harnesses[module]
        if harness is None:
            failures += 1
            continue
        with own_home(runner, module):
            code, out, err = runner.run_harness(harness, case['proc'], case['seed'], 1, case['max_len'])
        if f"CASE {case['proc']} " not in out:
            # The procedure or hook was renamed or removed: nothing ran, so nothing is proven.
            failures += 1
            print(f'NOT FOUND   {path.name}: the harness has no case {case["proc"]}')
        elif code != 0:
            failures += 1
            print(f'STILL FAILS {path.name}: {signature_of(code, err)}')
        else:
            print(f'fixed       {path.name}')
    return failures


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('modules', nargs='*', help='stdlib modules (default: every one in targets.json)')
    add_jaic_argument(parser, profile='release', type=str)
    parser.add_argument('--count', type=int, default=200, help='seeds per procedure')
    parser.add_argument('--seed', type=int, default=1, help='first seed')
    parser.add_argument('--max-len', type=int, default=256, help='bound on generated lengths')
    parser.add_argument('--timeout', type=float, default=60, help='seconds per harness run; a hang is a finding')
    parser.add_argument('--only', help='fuzz only procedures whose name ends with this')
    parser.add_argument('--scratch', help='scratch folder (default: a fresh temporary one)')
    parser.add_argument('--stdlib', default=str(ROOT / 'stdlib'), help='stdlib folder to fuzz')
    parser.add_argument('--engine', action='store_true', help='coverage-guided: build with -sanitize address,fuzzer and run libFuzzer')
    parser.add_argument('--time', type=int, default=60, help='engine seconds per module')
    parser.add_argument('--engine-max-len', type=int, default=512, help='engine input size bound in bytes')
    parser.add_argument('--opt', default='O0', help='optimization level of the engine build')
    parser.add_argument('--corpus', default=str(ROOT / 'fuzz/corpus/stdlib'))
    parser.add_argument('--artifacts', default=str(ROOT / 'fuzz/artifacts/stdlib'))
    parser.add_argument('--matrix', action='store_true', help='print the nightly workflow matrix (the fuzzed modules in groups) and exit')
    parser.add_argument('--list', action='store_true', help='print the fuzzed modules and exit')
    parser.add_argument('--no-sandbox', action='store_true')
    parser.add_argument('--write-regressions', action='store_true', help='store new findings under fuzz/regressions/stdlib')
    parser.add_argument('--replay', action='store_true', help='re-run the stored cases instead of fuzzing')
    parser.add_argument('--regressions', default=str(ROOT / 'fuzz/regressions/stdlib'))
    args = parser.parse_args()

    if args.matrix:
        print(json.dumps(matrix(load_config()), separators=(',', ':')))
        return 0
    if args.list:
        print('\n'.join(fuzzed_modules(load_config())))
        return 0

    runner = Runner(args)
    if args.replay:
        return 1 if replay(runner, Path(args.regressions)) else 0

    modules = args.modules or fuzzed_modules(runner.config, runner.stdlib)
    new = 0
    for module in modules:
        with own_home(runner, module):
            report = engine_module(runner, module) if args.engine else fuzz_module(runner, module)
        print(f'{module}: {len(report.procs)} cases, {report.calls} calls, {len(report.skipped)} not fuzzable'
              + (f', {report.coverage}' if report.coverage else ''))
        for line in report.skipped:
            print(f'  not fuzzable: {line}')
        if report.error:
            new += 1
            print(f'  FAILED {module}: {report.error}')
        for f in report.findings:
            label = 'known' if f.known else 'FOUND'
            where = f'input={f.input}' if f.input else f'seed={f.seed} max_len={f.max_len}'
            print(f'  {label} {f.proc} {where}: {f.signature}')
            if f.signature == 'artifact runs clean alone':
                print('    ' + f.stderr.replace('\n', '\n    ').rstrip())
            if not f.known:
                new += 1
                if args.write_regressions:
                    print(f'    stored {write_regression(f, Path(args.regressions)).relative_to(ROOT)}')
    print(f'{new} new finding(s)')
    return 1 if new else 0


if __name__ == '__main__':
    sys.exit(main())
