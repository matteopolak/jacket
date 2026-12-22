"""`compile`: time one or more compilers on the same workloads, interleaved and gated on correctness."""
from __future__ import annotations

import argparse
import os
import re
import shutil
import statistics
import sys
from dataclasses import dataclass, replace
from pathlib import Path

from bench import common
from bench.common import Defaults
from bench.compile_report import render
from bench import program_facts
from bench.dialects import Compiler, Invocation, Mode, Request, expand, parse_compiler
from bench.measure import Run, run_measured, warm_file_cache
from bench.provenance import binary_facts
from repo_output import output_dir
from bench.results import ROOT, Report, Result
from bench.sandbox import Sandbox, environment, scratch_folder
from bench.sizes import facts_of
from bench.stages import Bucket, Stages
from bench.stats import Stat
from toolkit.process import output
from toolkit.repo import library_reads
from bench.workloads import Source, Workload, all_workloads
from corpus.upstream_sandbox import llvm_prefixes

DEFAULTS = Defaults(repeat=5, warmup=1, threshold=0.10, min_seconds=0.10, timeout=900)


def add_arguments(parser: argparse.ArgumentParser) -> None:
    parser.add_argument('--compiler', action='append', metavar='NAME=PATH', default=[],
                        help='a jaic binary to time (repeatable; default jaic=target/release/jaic)')
    parser.add_argument('--backends', default='',
                        help='comma-separated code generators (llvm, direct); each compiler runs once per '
                             'backend, named NAME.BACKEND')
    parser.add_argument('--targets', default='',
                        help='comma-separated target triples; each compiler runs once per target, and programs '
                             "built for another machine are not run")
    parser.add_argument('--flags', default='', metavar='FLAGS',
                        help="more jaic flags for every compiler, as one string (--flags='-no_debug_info -O0')")
    parser.add_argument('--build-once', action='store_true',
                        help='for programs that also run: build once, then time only their runs '
                             '(--repeat runs after --warmup) and write no compile result')
    parser.add_argument('--count-instructions', action='store_true',
                        help="one more untimed run per result that counts the compiler's retired instructions "
                             '(perf on Linux, /usr/bin/time on macOS)')
    parser.add_argument('--modes', default=','.join(m.value for m in Mode),
                        help='comma-separated subset of ' + ', '.join(m.value for m in Mode))
    parser.add_argument('--categories', default='', help='comma-separated substrings of category names to run')
    parser.add_argument('--sandbox-read', action='append', metavar='PATH', default=[],
                        help='another path the sandboxed compilers may read (repeatable)')
    parser.add_argument('--no-sandbox', action='store_true',
                        help='run compilers and programs with full network and file access (see sandbox.py)')
    common.add_common_arguments(parser, 'compile', DEFAULTS)


# ------------------------------------------------------------------------------------------- jobs

@dataclass(frozen=True)
class Job:
    workload: Workload
    mode: Mode

    @property
    def key(self) -> str:
        return f'{self.workload.name}/{self.mode.value}'


def plan_jobs(args: argparse.Namespace) -> list[Job]:
    modes = {Mode(name) for name in args.modes.split(',') if name}
    categories = [c for c in args.categories.split(',') if c]
    jobs = []
    chosen = [w for w in all_workloads()
              if not categories or any(c in w.category.value for c in categories)]
    common.check_only(args.only, [f'{w.name}/{m.value}' for w in chosen for m in w.modes])
    for workload in chosen:
        jobs += [Job(workload, mode) for mode in workload.modes
                 if mode in modes and common.selected(args.only, f'{workload.name}/{mode.value}')]
    return jobs


def default_compilers() -> list[Compiler]:
    return [parse_compiler(f'jaic={common.default_binary("jaic")}')]


# link.exe prints this when an executable exports symbols; toolchain noise, not compiler output.
LINKER_NOISE = re.compile(r'^\s*Creating library .+ and object .+$')


def normalized(text: str) -> list[str]:
    """Output lines to compare, without blank lines and linker chatter."""
    return [line.rstrip() for line in text.splitlines()
            if line.strip() and not LINKER_NOISE.match(line.rstrip())]


# ----------------------------------------------------------------------------------- one workload

@dataclass
class Attempt:
    """One compiler's warmed-up first run of a job: whether it worked, and what the program printed."""
    run: Run
    program_output: list[str]
    error: str = ''
    backend: str = ''  # the code generator that wrote the build, when the compiler says
    fallback: str = ''  # why that is not the one asked for, when the compiler says


class JobRunner:
    def __init__(self, compilers: list[Compiler], scratch: Path, args: argparse.Namespace):
        self.compilers = compilers
        self.scratch = scratch
        self.args = args
        self.sandbox = self.program_sandbox = None
        if not args.no_sandbox:
            extra = [Path(p).resolve() for p in args.sandbox_read]
            # A compiler reads its own install (its modules); a program it built gets only the extra paths.
            self.sandbox = Sandbox(reads=[*(r for c in compilers for r in install_reads(c)), *extra], writes=[scratch])
            self.program_sandbox = Sandbox(reads=extra, writes=[scratch])
        self.env = environment(scratch) if self.sandbox else None
        # The source of the job being run, which adds what its compiles need (built native libraries).
        self.source: Source | None = None

    def close(self) -> None:
        """Release what the sandbox set up outside the process (Windows: the container and its grants)."""
        for sandbox in (self.sandbox, self.program_sandbox):
            if sandbox:
                sandbox.close()

    def measure(self, command: list[str], cwd: Path | None, env: dict[str, str] | None = None,
                program: bool = False) -> Run:
        """Run a compiler, or with `program` a program a compiler built, inside its sandbox unless
        `--no-sandbox`."""
        sandbox = self.program_sandbox if program else self.sandbox
        if sandbox:
            command = sandbox.wrap(command)
        env = {**(self.env if self.sandbox else os.environ), **(env or {})}
        if self.source:
            env = self.source.environment(env)
        return run_measured(command, cwd=cwd, env=env, timeout=self.args.timeout)

    def request(self, job: Job, compiler: Compiler, workdir: Path) -> Request:
        plan = job.workload.plans[job.mode]
        where = self.scratch / 'work' / job.workload.name / job.mode.value / compiler.name
        where.mkdir(parents=True, exist_ok=True)
        import_dirs = tuple(str((workdir / directory).resolve()) for directory in plan.import_dirs)
        return Request(workdir / plan.entry, workdir, job.mode, plan.metaprogram_args, where, plan.redirect_output,
                       import_dirs)

    def compile(self, compiler: Compiler, invocation: Invocation) -> Run:
        if invocation.executable:
            invocation.executable.unlink(missing_ok=True)
        return self.measure(invocation.command, invocation.cwd)

    def execute(self, invocation: Invocation, args: tuple[str, ...] = ()) -> Run | None:
        """Run the executable a build wrote, with `args` (None when there is none)."""
        if invocation.executable and invocation.executable.exists():
            return self.measure([str(invocation.executable), *args], invocation.cwd, program=True)
        return None

    def attempt(self, job: Job, compiler: Compiler, invocation: Invocation) -> Attempt:
        # This first run is not timed, so it can ask the compiler which code generator wrote the build.
        verbose = job.mode.writes_executable
        run = self.compile(compiler, replace(invocation, command=[invocation.command[0], '-verbose',
                                                                  *invocation.command[1:]]) if verbose else invocation)
        backend = compiler.dialect.backend_used(run) if verbose else ''
        fallback = compiler.dialect.fallback_reason(run) if verbose else ''
        if not run.ok:
            return Attempt(run, [], run.failure(), backend, fallback)
        program_output = normalized(run.stdout)
        if job.mode.writes_executable and job.workload.compare_output and compiler.runs:
            program = self.execute(invocation, job.workload.run_args)
            if program is None:
                return Attempt(run, [], 'the build wrote no executable', backend, fallback)
            if not program.ok:
                return Attempt(run, [], f'the program failed: {program.failure()}', backend, fallback)
            program_output = normalized(program.stdout)
        return Attempt(run, program_output, backend=backend, fallback=fallback)

    def gate(self, job: Job, attempts: dict[str, Attempt]) -> str:
        """'' when every compiler built the job and agrees on the output, otherwise why the job is not timed.
        Only compilers that run their programs are compared."""
        failed = {name: a.error for name, a in attempts.items() if a.error}
        if failed:
            return '; '.join(f'{name}: {error}' for name, error in failed.items())
        names = [c.name for c in self.compilers if c.name in attempts and c.runs]
        if len(names) > 1 and job.workload.compare_output:
            first = attempts[names[0]].program_output
            for name in names[1:]:
                other = attempts[name].program_output
                if other != first:
                    return f'output differs ({names[0]} vs {name}): {first_difference(first, other)}'
        return ''

    def run(self, job: Job) -> dict[str, Result]:
        """Results keyed `<workload>/<mode>/<compiler>` (and `<workload>/run-<mode>/<compiler>` for the
        generated program's own runtime)."""
        workload = job.workload
        self.source = workload.source
        missing = workload.source.available()
        if missing:
            return {f'{job.key}/{c.name}': Result.skipped(missing) for c in self.compilers}
        workdir = workload.source.materialize(self.scratch)
        entry = next(iter(workload.plans.values())).entry
        facts = facts_of(workload.source.measured(workdir, entry)).to_json()
        info = {'category': workload.category.value, 'source': facts}
        requests = {c.name: self.request(job, c, workdir) for c in self.compilers}
        invocations = {c.name: c.dialect.invocation(c.path, requests[c.name], c.flags) for c in self.compilers}
        warm_file_cache(workdir)
        attempts = {c.name: self.attempt(job, c, invocations[c.name]) for c in self.compilers}
        # A compiler that cannot build the job fails on its own; the others are timed without it.
        results = {f'{job.key}/{c.name}': Result.failed(attempts[c.name].error, **info)
                   for c in self.compilers if attempts[c.name].error}
        built = [c for c in self.compilers if not attempts[c.name].error]
        if not built:
            return results
        reason = self.gate(job, {c.name: attempts[c.name] for c in built})
        if reason:
            make = Result.failed if len(built) == 1 else Result.skipped
            return {**results, **{f'{job.key}/{c.name}': make(reason, **info) for c in built}}
        if self.args.build_once and workload.runtime and job.mode.writes_executable:
            results.update(self.time_runs(job, built, invocations, info))
            return tag_backends(results, attempts)
        for _ in range(max(0, self.args.warmup - 1)):
            for c in built:
                self.compile(c, invocations[c.name])
        samples = self.rounds(job, built, invocations)
        results.update(self.summarize(job, built, samples, info))
        if job.mode is Mode.INTERP:
            self.count_instructions(job, built, invocations, results)
        if self.args.count_instructions:
            self.count_compiler_instructions(job, built, invocations, results)
        return tag_backends(results, attempts)

    def time_runs(self, job: Job, compilers: list[Compiler], invocations: dict[str, Invocation],
                  info: dict) -> dict[str, Result]:
        """The runs of the programs `compilers` built (already built and run once by `attempt`): `--warmup` runs
        not timed, then `--repeat` timed rounds, every program once per round. Results are keyed
        `<workload>/run-<mode>/<compiler>`."""
        workload = job.workload
        runnable = [c for c in compilers if c.runs]
        for _ in range(max(0, self.args.warmup - 1)):
            for c in runnable:
                self.execute(invocations[c.name], workload.run_args)
        runs: dict[str, list[Run | None]] = {c.name: [] for c in runnable}
        for _ in range(self.args.repeat):
            for c in runnable:
                runs[c.name].append(self.execute(invocations[c.name], workload.run_args))
        results = {}
        for c in runnable:
            key = f'{workload.name}/run-{job.mode.value}/{c.name}'
            failure = next((r.failure() if r else 'the build wrote no executable' for r in runs[c.name]
                            if r is None or not r.ok), None)
            if failure:
                results[key] = Result.failed(f'the program failed: {failure}', **info)
                continue
            executable = invocations[c.name].executable
            results[key] = result_of(runs[c.name], {**info, 'binary_bytes': executable.stat().st_size})
        return results

    def count_compiler_instructions(self, job: Job, compilers: list[Compiler], invocations: dict[str, Invocation],
                                    results: dict[str, Result]) -> None:
        """One more run per compiler under a hardware counter (not timed): the compiler's retired
        instructions, which vary far less between runs than its time."""
        for c in compilers:
            invocation = invocations[c.name]
            counted = program_facts.counter_command(invocation.command)
            result = results.get(f'{job.key}/{c.name}')
            if not counted or not result:
                continue
            command, pattern = counted
            if invocation.executable:
                invocation.executable.unlink(missing_ok=True)
            run = self.measure(command, invocation.cwd)
            counters = program_facts.parse_counters(run.stderr, pattern) if run.ok else {}
            for key, value in counters.items():
                result.info[f'compiler_{key}'] = value

    def count_instructions(self, job: Job, compilers: list[Compiler], invocations: dict[str, Invocation],
                           results: dict[str, Result]) -> None:
        """One more run per compiler that can count interpreted instructions (not timed)."""
        for c in compilers:
            if not c.dialect.profiling_flags:
                continue
            invocation = invocations[c.name]
            # The flags go right after the compiler: anything after a lone `-` is the metaprogram's.
            command = [invocation.command[0], *c.dialect.profiling_flags, *invocation.command[1:]]
            run = self.measure(command, invocation.cwd, {})
            count = c.dialect.instruction_count(run)
            result = results.get(f'{job.key}/{c.name}')
            if count and result:
                result.info['interp_instructions'] = count

    def rounds(self, job: Job, compilers: list[Compiler], invocations: dict[str, Invocation]) -> dict[str, list[Sample]]:
        """Compile in rounds, every compiler once per round (A B A B), so drift hits all of them equally."""
        samples: dict[str, list[Sample]] = {c.name: [] for c in compilers}
        for _ in range(self.args.repeat):
            for c in compilers:
                invocation = invocations[c.name]
                run = self.compile(c, invocation)
                program = (self.execute(invocation, job.workload.run_args)
                           if job.workload.runtime and c.runs and run.ok else None)
                samples[c.name].append(Sample(run, c.dialect.detail(run) if run.ok else {}, program,
                                              invocation.executable.stat().st_size
                                              if invocation.executable and invocation.executable.exists() else 0))
        return samples

    def summarize(self, job: Job, compilers: list[Compiler], samples: dict[str, list[Sample]],
                  info: dict) -> dict[str, Result]:
        results = {}
        for c in compilers:
            mine = samples[c.name]
            bad = next((s.run for s in mine if not s.run.ok), None)
            if bad:
                results[f'{job.key}/{c.name}'] = Result.failed(bad.failure(), **info)
                continue
            binary = max((s.binary_bytes for s in mine), default=0)
            detail = stage_stats([s.detail for s in mine])
            codegen = codegen_rates(c.dialect.codegen_input(mine[0].run), info['source'].get('lines', 0),
                                    detail.get(Bucket.CODEGEN.value))
            parts = codegen_stages([c.dialect.codegen_stages(s.run) for s in mine])
            results[f'{job.key}/{c.name}'] = result_of([s.run for s in mine], {
                **info, **({'binary_bytes': binary} if binary else {}), **codegen,
                **({'codegen_stages': parts} if parts else {})}, detail=detail)
            programs = [s.program for s in mine]
            if job.workload.runtime and c.runs and all(p and p.ok for p in programs):
                results[f'{job.workload.name}/run-{job.mode.value}/{c.name}'] = result_of(
                    programs, {**info, 'binary_bytes': binary})
        return results


def tag_backends(results: dict[str, Result], attempts: dict[str, Attempt]) -> dict[str, Result]:
    """Note in each result which code generator its compiler's build used (`info['backend_used']`) and, when
    it was not the one asked for, why (`info['fallback_reason']`), from the first run, which asked the compiler.
    Results are keyed `<workload>/<mode>/<compiler>`."""
    for key, result in results.items():
        attempt = attempts.get(key.rsplit('/', 1)[1])
        if attempt and attempt.backend:
            result.info['backend_used'] = attempt.backend
        if attempt and attempt.fallback:
            result.info['fallback_reason'] = attempt.fallback
    return results


@dataclass
class Sample:
    run: Run
    detail: Stages
    program: Run | None
    binary_bytes: int


def codegen_rates(given: tuple[int, int] | None, lines: int, seconds: Stat | None) -> dict:
    """How much code generation got through per second: source lines and the IR instructions it was given
    (`jaic-codegen-input`), over the median `codegen` bucket. Empty for a build that wrote no native code.

    >>> codegen_rates((10, 5000), 200, Stat.of([0.5]))
    {'codegen_ir_instructions': 5000, 'codegen_lines_per_second': 400.0, 'codegen_ir_per_second': 10000.0}
    """
    if given is None:
        return {}
    rates: dict = {'codegen_ir_instructions': given[1]}
    if seconds and seconds.median > 0:
        if lines:
            rates['codegen_lines_per_second'] = lines / seconds.median
        rates['codegen_ir_per_second'] = given[1] / seconds.median
    return rates


def codegen_stages(rounds: list[dict[str, tuple[float, float]]]) -> dict[str, dict[str, float]]:
    """Per stage of code generation, the median over the rounds of its span and its summed time.

    >>> codegen_stages([{'emit': (0.1, 0.4)}, {'emit': (0.3, 0.8)}, {'emit': (0.2, 0.6)}])
    {'emit': {'span': 0.2, 'summed': 0.6}}
    """
    names = list(dict.fromkeys(name for stages in rounds for name in stages))
    return {name: {'span': statistics.median(r[name][0] for r in rounds if name in r),
                   'summed': statistics.median(r[name][1] for r in rounds if name in r)}
            for name in names}


def result_of(runs: list[Run], info: dict, detail: dict[str, Stat] | None = None) -> Result:
    return Result(wall=Stat.of([r.wall for r in runs]), cpu=Stat.of([r.cpu for r in runs]),
                  rss_mib=Stat.of([r.rss_mib for r in runs]), detail=detail or {}, info=info)


def stage_stats(rounds: list[Stages]) -> dict[str, Stat]:
    """Per bucket, the spread of its seconds over the rounds."""
    return {bucket.value: Stat.of([stages.get(bucket, 0.0) for stages in rounds])
            for bucket in Bucket if any(bucket in stages for stages in rounds)}


def first_difference(a: list[str], b: list[str]) -> str:
    for index, (x, y) in enumerate(zip(a, b)):
        if x != y:
            return f'line {index + 1}: {x[:60]!r} vs {y[:60]!r}'
    extra = (a if len(a) > len(b) else b)[min(len(a), len(b))]
    return f'{len(a)} lines vs {len(b)} lines, the first extra one {extra[:60]!r}'


def install_reads(compiler: Compiler) -> list[Path]:
    """What a compiler reads besides the workload: its own install. A build reads the stdlib and
    native libraries of the checkout it was built in (or `JAIC_STDLIB` / `JAIC_NATIVE_LIBS`), or the ones
    unpacked next to it in a release, and links with the LLVM install the environment names. A binary in a `bin/` folder reads the whole install around it,
    where compilers keep their modules."""
    folder = compiler.path.parent
    # A `~/bin` is no install: its parent is the whole home folder.
    install = folder.name == 'bin' and folder.parent != Path.home()
    reads = [folder.parent if install else folder, *library_reads(ROOT / 'stdlib'), output_dir('native-libs'), *library_folders(compiler.path),
             *llvm_prefixes()]
    if stdlib := os.environ.get('JAIC_STDLIB'):
        reads += library_reads(Path(stdlib).resolve())
    if native := os.environ.get('JAIC_NATIVE_LIBS'):
        reads.append(Path(native).resolve())
    return [r for r in reads if r.exists()]


def library_folders(binary: Path) -> list[Path]:
    """The folders of the shared libraries `binary` links outside the system, directly or through
    another of them (a development jaic links Homebrew's LLVM, which links z3), both as named and with
    symlinks resolved."""
    folders: set[Path] = set()
    pending, seen = [binary], set()
    while pending:
        current = pending.pop()
        for name in linked_libraries(current):
            library = Path(name)
            if library in seen or not library.is_absolute() or name.startswith(('/usr/lib', '/System', '/lib')):
                continue
            seen.add(library)
            folders |= {library.parent, library.resolve().parent}
            pending.append(library)
    return sorted(folders)


def linked_libraries(binary: Path) -> list[str]:
    if sys.platform == 'darwin':
        return [line.split(' (')[0].strip() for line in output('otool', '-L', str(binary)).splitlines()[1:]]
    if sys.platform.startswith('linux'):
        return [line.split('=>')[-1].split(' (')[0].strip() for line in output('ldd', str(binary)).splitlines()]
    return []


# ----------------------------------------------------------------------------------------- command

def compiler_info(compiler: Compiler) -> dict:
    return {**compiler.describe(), **binary_facts(compiler.path)}


def run(args: argparse.Namespace) -> int:
    common.check_arguments(args)
    try:
        compilers = [parse_compiler(spec) for spec in args.compiler] or default_compilers()
    except ValueError as error:
        sys.exit(str(error))
    flags = tuple(common.split_command(args.flags))
    compilers = [replace(c, flags=(*c.flags, *flags)) for c in compilers]
    compilers = expand(compilers, [b for b in args.backends.split(',') if b],
                       [t for t in args.targets.split(',') if t])
    names = [c.name for c in compilers]
    if len(set(names)) != len(names):
        sys.exit('--compiler names must be distinct')
    if args.count_instructions and not program_facts.counter_command(['true']):
        sys.exit('--count-instructions needs perf on Linux (apt install linux-tools-generic) or /usr/bin/time on macOS')
    jobs = plan_jobs(args)
    if args.list:
        for job in jobs:
            print(f'{job.key:40} {job.workload.category.value}')
        return 0
    if not args.no_sandbox:
        why = Sandbox.available()
        if why:
            sys.exit(f'cannot sandbox the compilers: {why}; install it or pass --no-sandbox')
    for compiler in compilers:
        if not compiler.path.exists():
            sys.exit(f'{compiler.path} (compiler {compiler.name}) not found; build jaic with '
                     'cargo build --release -p jaic-cli or pass --compiler NAME=PATH')
        warm_file_cache(compiler.path)
    report = Report('compile', {'repeat': args.repeat, 'warmup': args.warmup, 'modes': args.modes,
                                **({'backends': args.backends} if args.backends else {}),
                                **({'targets': args.targets} if args.targets else {}),
                                **({'flags': args.flags} if args.flags else {})},
                    {c.name: compiler_info(c) for c in compilers})
    scratch = scratch_folder('bench-compile-')
    runner = JobRunner(compilers, scratch, args)
    try:
        for job in jobs:
            results = runner.run(job)
            report.results.update(results)
            common.print_progress(job.key, progress_text(results))
    finally:
        runner.close()
        shutil.rmtree(scratch, ignore_errors=True)
    return common.finish(report, render(report), args)


def progress_text(results: dict[str, Result]) -> str:
    parts = []
    for key, result in results.items():
        name = key.rsplit('/', 1)[1]
        parts.append(f'{name} {result.wall.median:.3f}s' if result.wall else f'{name} {result.status.value}')
    return '  '.join(parts)
