"""How to ask a jaic binary for a mode, and how to read its timing output.

`JaicDialect` builds the command line for each `Mode` (`-check`, `-interp`, `-o`) and reads the `-timings_raw`
and `-profile` reports jaic prints.
"""
from __future__ import annotations

import os
import platform
import re
from dataclasses import dataclass, field, replace
from enum import Enum
from pathlib import Path

from bench.measure import Run
from bench.stages import JaicTimings, StageParser, Stages, with_total


# Executables carry this suffix on Windows. Compilers add it to a name that has none (`-exe program`),
# so command lines name the program without it and paths to the file are built with it.
EXE_SUFFIX = '.exe' if os.name == 'nt' else ''


def executable_file(folder: Path, name: str = 'program') -> Path:
    return folder / (name + EXE_SUFFIX)


class Mode(str, Enum):
    CHECK = 'check'          # parse, check and run compile-time code; write nothing
    BUILD = 'build'          # the default build: an unoptimized executable
    OPTIMIZED = 'optimized'  # `-o`
    INTERP = 'interp'        # run the program inside the compiler

    @property
    def writes_executable(self) -> bool:
        return self in (Mode.BUILD, Mode.OPTIMIZED)


@dataclass(frozen=True)
class Request:
    """What to compile: `entry` (a file in `workdir`), the mode, extra arguments for the build metaprogram
    (after a lone `-`), and where scratch files and the executable go."""
    entry: Path
    workdir: Path
    mode: Mode
    metaprogram_args: tuple[str, ...]
    scratch: Path
    redirect_output: bool = True
    # Module folders to search, absolute.
    import_dirs: tuple[str, ...] = ()

    @property
    def executable(self) -> Path:
        return executable_file(self.scratch)

    @property
    def entry_arg(self) -> str:
        """The entry as named on a command line run from `workdir`."""
        return self.entry.relative_to(self.workdir).as_posix()


@dataclass(frozen=True)
class Invocation:
    command: list[str]
    cwd: Path
    executable: Path | None = None  # what a successful build writes


class JaicDialect:
    name = 'jaic'
    MODE_FLAGS = {Mode.CHECK: ['-check'], Mode.BUILD: [], Mode.OPTIMIZED: ['-o'], Mode.INTERP: ['-interp']}

    REPORT_FLAGS = ['-timings_raw']

    def __init__(self) -> None:
        self.parser: StageParser = JaicTimings()

    def invocation(self, compiler: Path, request: Request, flags: tuple[str, ...] = ()) -> Invocation:
        """The command for `request`, with the compiler's own `flags` (`-backend direct`) after the mode's."""
        command = [str(compiler), request.entry_arg, *self.MODE_FLAGS[request.mode], *flags, *self.REPORT_FLAGS,
                   *self.import_flags(request.import_dirs)]
        executable = request.executable if request.mode.writes_executable else None
        if executable and request.redirect_output:
            command += ['-exe', str(executable.with_suffix(''))]
        if request.metaprogram_args:
            command += ['-', *request.metaprogram_args]
        return Invocation(command, request.workdir, executable if request.redirect_output else None)

    def import_flags(self, import_dirs: tuple[str, ...]) -> list[str]:
        return [flag for directory in import_dirs for flag in ('-I', directory)]

    def detail(self, run: Run) -> Stages:
        """Seconds per bucket from the `-timings_raw` report, with the run's wall time as the total."""
        return with_total(self.parser.parse(run.stderr), run.wall)

    # `-profile` makes the interpreter count IR instructions. The count barely varies between runs,
    # so it shows small interpreter changes that wall time hides.
    profiling_flags = ['-profile']
    PROFILE_LINE = re.compile(r'interpreter profile: (\d+) instructions')

    def instruction_count(self, run: Run) -> int | None:
        match = self.PROFILE_LINE.search(run.stderr)
        return int(match[1]) if match else None

    # `-verbose` names the code generator that wrote the build (and says when it is not the one asked for).
    BACKEND_LINE = re.compile(r'^\s*backend +([\w-]+)\b', re.MULTILINE)

    def backend_used(self, run: Run) -> str:
        """The code generator that built what `run` compiled with `-verbose` ('' when it says none).

        >>> JaicDialect().backend_used(Run(1, 1, 1, 0, '', '  backend    llvm X.Y.Z (fallback: no -o)\\n'))
        'llvm'
        """
        match = self.BACKEND_LINE.search(run.stderr)
        return match[1] if match else ''

    FALLBACK_LINE = re.compile(r'^\s*backend +\w+ .*\(fallback: (.*)\)\s*$', re.MULTILINE)

    def fallback_reason(self, run: Run) -> str:
        """Why another code generator than the one asked for wrote the build ('' when none did).

        >>> JaicDialect().fallback_reason(Run(1, 1, 1, 0, '', '  backend    llvm X.Y.Z (fallback: no -o)\\n'))
        'no -o'
        """
        match = self.FALLBACK_LINE.search(run.stderr)
        return match[1] if match else ''

    # `-timings_raw` also reports what the code generator was given: functions and IR instructions.
    CODEGEN_INPUT_LINE = re.compile(r'^jaic-codegen-input: (\d+) (\d+)$', re.MULTILINE)

    # And per stage of code generation: `jaic-codegen-stage: <stage> <span> <summed> <calls>`.
    CODEGEN_STAGE_LINE = re.compile(r'^jaic-codegen-stage: (\w+) (\d+(?:\.\d+)?) (\d+(?:\.\d+)?) \d+$', re.MULTILINE)

    def codegen_stages(self, run: Run) -> dict[str, tuple[float, float]]:
        """Seconds per stage of code generation: (span, summed over units), from `-timings_raw`."""
        return {m[1]: (float(m[2]), float(m[3])) for m in self.CODEGEN_STAGE_LINE.finditer(run.stderr)}

    def codegen_input(self, run: Run) -> tuple[int, int] | None:
        """(functions, IR instructions) the build handed its code generator, or None for a build that wrote
        no native code."""
        match = self.CODEGEN_INPUT_LINE.search(run.stderr)
        return (int(match[1]), int(match[2])) if match else None


@dataclass(frozen=True)
class Compiler:
    """A jaic binary under a name, with `flags` added to every command (`--backends`, `--targets`).
    `runs` is False for a compiler that builds for another machine: its programs are not run."""
    name: str
    path: Path
    dialect: JaicDialect = field(default_factory=JaicDialect)
    flags: tuple[str, ...] = ()
    runs: bool = True

    def describe(self) -> dict:
        return {'path': str(self.path), **({'flags': list(self.flags)} if self.flags else {})}


def host_target() -> str | None:
    """This machine's target triple as jaic names it, or None for one the benchmarks do not know."""
    machine = platform.machine().lower()
    cpu = {'x86_64': 'x86_64', 'amd64': 'x86_64', 'arm64': 'aarch64', 'aarch64': 'aarch64'}.get(machine)
    system = {'Linux': 'unknown-linux-gnu', 'Darwin': 'apple-darwin', 'Windows': 'pc-windows-msvc'}.get(
        platform.system())
    return f'{cpu}-{system}' if cpu and system else None


def expand(compilers: list[Compiler], backends: list[str], targets: list[str]) -> list[Compiler]:
    """Each compiler once per backend and target, named `<name>.<backend>.<target>`, with `-backend` and
    `-target` added to its commands. A compiler for a target other than this machine's does not run what
    it builds.

    >>> [c.name for c in expand([Compiler('jaic', Path('jaic'))], ['llvm', 'direct'], [])]
    ['jaic.llvm', 'jaic.direct']
    """
    host = host_target()
    out = []
    for compiler in compilers:
        for backend in backends or [None]:
            for target in targets or [None]:
                flags = (*compiler.flags, *(('-backend', backend) if backend else ()),
                         *(('-target', target) if target else ()))
                name = '.'.join([compiler.name, *(part for part in (backend, target) if part)])
                out.append(replace(compiler, name=name, flags=flags,
                                   runs=compiler.runs and (target is None or target == host)))
    return out


def parse_compiler(spec: str) -> Compiler:
    """`NAME=PATH` as a `Compiler`."""
    name, separator, path = spec.partition('=')
    if not separator or not name or not path:
        raise ValueError(f'--compiler wants NAME=PATH, got {spec!r}')
    return Compiler(name, Path(path).expanduser().resolve())
