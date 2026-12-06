"""How to ask a jaic binary for a mode, and how to read its timing output.

`JaicDialect` builds the command line for each `Mode` (`-check`, `-interp`, `-o`) and reads the `-timings`
and `-profile` reports jaic prints.
"""
from __future__ import annotations

import os
import re
from dataclasses import dataclass, field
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

    REPORT_FLAGS = ['-timings']

    def __init__(self) -> None:
        self.parser: StageParser = JaicTimings()

    def invocation(self, compiler: Path, request: Request) -> Invocation:
        command = [str(compiler), request.entry_arg, *self.MODE_FLAGS[request.mode], *self.REPORT_FLAGS,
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
        """Seconds per bucket from the `-timings` report, with the run's wall time as the total."""
        return with_total(self.parser.parse(run.stderr), run.wall)

    # `-profile` makes the interpreter count IR instructions. The count barely varies between runs,
    # so it shows small interpreter changes that wall time hides.
    profiling_flags = ['-profile']
    PROFILE_LINE = re.compile(r'interpreter profile: (\d+) instructions')

    def instruction_count(self, run: Run) -> int | None:
        match = self.PROFILE_LINE.search(run.stderr)
        return int(match[1]) if match else None


@dataclass(frozen=True)
class Compiler:
    name: str
    path: Path
    dialect: JaicDialect = field(default_factory=JaicDialect)

    def describe(self) -> dict:
        return {'path': str(self.path)}


def parse_compiler(spec: str) -> Compiler:
    """`NAME=PATH` as a `Compiler`."""
    name, separator, path = spec.partition('=')
    if not separator or not name or not path:
        raise ValueError(f'--compiler wants NAME=PATH, got {spec!r}')
    return Compiler(name, Path(path).expanduser().resolve())
