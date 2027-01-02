"""Runs the library comparison benchmarks (`benchmarks/compare/<name>/benches`) with `jacket bench`.

Each comparison measures a Jacket library next to the community libraries it replaces. The community
sources are third-party and unreviewed, so the whole `jacket bench` run (the build, the compile-time code
and the benchmark program) goes inside `bench.sandbox.Sandbox`: no network, writes only to a scratch
copy of the benchmark folder, reads limited to the system, the jacket build, the stdlib and the upstream
sources. Benchmark files import the community libraries through `-import_dir` (`corpus/upstream`);
nothing from there is copied.

A benchmark is named `WORKLOAD__LIBRARY` (for example `decode_api__jacket`); the report groups the
results by workload, one column per library.

    python3 tools/bench/library_compare.py json --out target/compare/json.md
    python3 tools/bench/library_compare.py regex --bench-arguments 'log_'
    python3 tools/bench/library_compare.py csv --libraries jacket,jaicsv --runs 10 --update-docs

`--update-docs` rewrites the comparison's results block (see `bench/doc_results.py`).

The programs live in `benchmarks/compare/<name>/` (`csv`, `hash-map`, `json`, `postgres`, `protobuf`, `regex`; `http` is run by `tools/bench/http_compare.py`). Pages in `docs/extensions` (mostly `comparisons.md`) hold the latest results between markers.

## Updating the results on a page

The results table on each page sits between two markers, named after the comparison:

```md
<!-- bench-results:json -->
...generated table and caption...
<!-- /bench-results:json -->
```
`--update-docs` needs `--runs 10` or more, rewrites what is between them when every benchmark succeeded in every run, and leaves the rest of the page byte-identical. A run without it touches no docs. The runner finds the page by its opening marker and stops with an error when the marker is missing, appears twice, or the closing marker is missing or comes first. A cell is a ratio to the first library, taken inside each run: the median over the runs, then the lowest and highest. The pages hold no times. A workload that only the first library and its variants (`jacket_static` for `jacket`) have is left out when other libraries run too. Run on an idle machine, and first compare the same build with itself (two `--runs 10` of `--libraries jacket`, then the ratios of the two `--json` files) to see how far a ratio moves by chance. The caption under the table gives the machine and OS, the date, the jacket commit (`+changes` when files outside `docs/` had uncommitted edits) and the command. The docs table leaves out the 95% intervals that `--out` keeps.

The commands that fill every page:

```sh
python3 tools/bench/library_compare.py json --libraries jacket,borrow,jaison,contiguous --runs 10 --update-docs
python3 tools/bench/library_compare.py regex --libraries jacket,jacket_static,uniform,rematch,rust,rust_dfa,re2,pcre2,ctre,hyperscan --runs 10 --update-docs
python3 tools/bench/library_compare.py hash-map --libraries hash_map,hash_table --per-item --runs 10 --update-docs
python3 tools/bench/library_compare.py csv --libraries jacket,jacket_borrow,jaicsv --runs 10 --update-docs
python3 tools/bench/library_compare.py protobuf --libraries jacket,borrow,unchecked,jai_protobuf --runs 10 --update-docs
python3 tools/bench/library_compare.py postgres --libraries jacket,libpq --runs 10 --update-docs
python3 tools/bench/http_compare.py --servers jacket,hyperserve,simplehttp --rounds 10 --update-docs
```
Commit the pages with the change that moved the numbers.

## Sandbox, naming and databases

- **Sandbox.** The community sources are third-party and unreviewed, so every build and run goes inside `bench.sandbox.Sandbox`: no network, limited reads, writes to a scratch folder. Postgres and HTTP use the `loopback` setting. Libraries are imported from `corpus/upstream` through `-import_dir`, never copied.
- **Native libraries.** A comparison with engines written in C, C++ or Rust keeps a `native/` folder (not copied into the project) with a `build.py` that builds one `libregexshim_<engine>` per engine and `benches/native-<library>.jai` files that bind them. The runner builds the shims for the `--libraries` it was given, removes the other `native-*.jai` files, and links the shims with `-link_arg`. They are our code and are built outside the sandbox, because the Rust crates and the pinned CTRE, RE2, Abseil, PCRE2 and Hyperscan sources need the network (RE2, PCRE2 and Hyperscan are built from the commits in `tools/test-data.toml`, never linked from what is installed; Hyperscan builds on x86-64 only); the benchmark process that loads them still runs inside it. A missing compiler, tool or library stops the build with the command that installs it.
- **Naming.** Benchmarks are called `WORKLOAD__LIBRARY` (`decode_api__jaison`). The driver makes one row per workload and one column per library, with ratios to the first `--libraries` entry. `--per-item` divides by `set_items`.
- **The loop.** Benchmarks prepare their input before the timer and pass input and result through `black_box`. A benchmark exits when a library rejects the input or returns a different result, so a failure path is never timed.
- **Database.** Postgres needs a server on `127.0.0.1:54329` (`PG_BENCH_URL` changes it) with a `bench` database loaded from `benchmarks/compare/postgres/setup.sql`, and `LIBPQ_DIR` naming the folder that holds `libpq` (nothing else is searched). The `point_select_tls` case needs TLS on, so the setup below makes a self-signed certificate. On macOS, `pg_ctl` stops with "postmaster became multithreaded" unless `LC_ALL` names a valid locale.

```sh
export LC_ALL=en_US.UTF-8
initdb -D "$DATA" -U postgres
openssl req -new -x509 -days 30 -nodes -subj /CN=localhost -keyout "$DATA/server.key" -out "$DATA/server.crt"
chmod 600 "$DATA/server.key" && echo "ssl = on" >> "$DATA/postgresql.conf"
pg_ctl -D "$DATA" -o "-h 127.0.0.1 -p 54329" -w start
createdb -h 127.0.0.1 -p 54329 -U postgres bench
psql -h 127.0.0.1 -p 54329 -U postgres bench -f benchmarks/compare/postgres/setup.sql
```
## Adding a comparison

- Add `benchmarks/compare/<name>/benches/<name>.jai` with `WORKLOAD__LIBRARY` benchmarks. List a library in `LOOPBACK` only when it talks to a local server. A shim only the scratch copy needs goes through `write_shims`.
- Check that every library gives the same answer before trusting a number.
- Put a section with a features table and the `bench-results:<name>` markers in `docs/extensions/comparisons.md`, then run with `--update-docs`.

## Options and environment

- `--runs` (default 1), `--jacket` (default: the release build in the cargo target directory), `--upstream` (default `corpus/upstream`), `--libraries` (default `jacket`), `--per-item`, `--throughput`, `--bench-arguments`, `--compiler-flags`, `--json`, `--out`, `--update-docs`.
- `PG_BENCH_URL`, `LIBPQ_DIR` for the Postgres comparison; `JAIC_NATIVE_LIBS` defaults to the checkout's native-libs output folder when it exists.
- Windows is not supported: the benchmarks would run outside the sandbox.

## Requirements

`tools/bench/sandbox.py`, `jacket bench`, `Extensions/Testing`, the upstream corpus, and for Postgres a local server and `libpq`. The regex comparison builds its engines, so it needs `git`, `cmake`, a C++ compiler, `pkg-config`, `cargo` and, for Hyperscan, `ragel`.
"""
from __future__ import annotations

import argparse
import json
import os
import platform
import shlex
import shutil
import statistics
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bench import quiet
from bench.cmd_compile import install_reads
from bench.dialects import parse_compiler
from bench.doc_results import caption, update_docs
from bench.sandbox import Sandbox, environment
from repo_output import host_platform, output_dir
from toolkit.repo import ROOT, cargo_binary, library_reads

COMPARE = ROOT / 'benchmarks' / 'compare'
SEPARATOR = '__'


def default_jacket() -> Path:
    return cargo_binary('jacket', 'release')


def jacket_stdlib(jacket: Path) -> list[Path]:
    """The library the jaic next to `jacket` uses. A build reads the stdlib of the checkout it was built
    in, which need not be this one. Only our own jaic is asked: it is a build of this project, never another
    compiler or community code."""
    jaic = jacket.with_name('jaic')
    if not jaic.is_file():
        return []
    result = subprocess.run([str(jaic), '-print_stdlib'], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, encoding='utf-8')
    folder = Path(result.stdout.strip()) if result.returncode == 0 else None
    return library_reads(folder.resolve()) if folder and folder.is_dir() else []


def sandbox_for(jacket: Path, upstream: Path, scratch: Path, extra_reads: list[Path], loopback: bool) -> Sandbox:
    if sys.platform == 'win32':
        # Not yet run on Windows: the servers, their loopback access and `jacket bench` are untried there.
        sys.exit('the library and HTTP comparisons are not supported on Windows (use compile or compare)')
    reads = [*install_reads(parse_compiler(f'jacket={jacket}')), *jacket_stdlib(jacket), upstream, Path(sys.base_prefix), *extra_reads]
    return Sandbox(reads=reads, writes=[scratch], loopback=loopback)


def machine() -> dict[str, str]:
    """CPU, memory and system of this machine, for the report header."""
    info = {'os': platform.platform(), 'cpu': platform.processor() or platform.machine()}
    if sys.platform == 'darwin':
        text = subprocess.run(['system_profiler', 'SPHardwareDataType'], capture_output=True, text=True, encoding='utf-8').stdout
        for line in text.splitlines():
            key, _, value = line.strip().partition(': ')
            if key in ('Chip', 'Total Number of Cores', 'Memory'):
                info[key.lower().replace(' ', '_')] = value
    load = quiet.load_average()
    info['load_average'] = ' '.join(f'{v:.2f}' for v in load)
    return info


def native_libraries(env: dict[str, str]) -> dict[str, str]:
    """`env` with JAIC_NATIVE_LIBS set to this checkout's native libraries (mbedtls, ...) when they were built."""
    natives = output_dir('native-libs', host_platform())
    if natives.is_dir():
        env.setdefault('JAIC_NATIVE_LIBS', str(natives))
    return env


def native_engines(project: Path, libraries: list[str]) -> list[str]:
    """Keeps in `project` the native-<library>.jai files of the libraries asked for and removes the others (`jacket
    bench` runs every file of benches/); returns the libraries that stay. `native-common.jai` is shared and stays."""
    wanted = []
    for path in sorted((project / 'benches').glob('native-*.jai')):
        library = path.stem.removeprefix('native-')
        if library == 'common':
            continue
        if library in libraries:
            wanted.append(library)
        else:
            path.unlink()
    return wanted


def build_natives(source: Path, wanted: list[str], folder: Path) -> list[str]:
    """Builds the shims of `wanted` (native/build.py, which needs the network for the pinned CTRE, RE2, Abseil, PCRE2 and Hyperscan sources and the Rust crates,
    and stops with an install hint when a toolchain or library is missing) into `folder`; returns the linker
    arguments that find them. The shims are our code, so they are built and loaded like any native library."""
    engines = sorted({'rust' if library.startswith('rust') else library for library in wanted})
    result = subprocess.run([sys.executable, '-I', str(source / 'native' / 'build.py'), '--out', str(folder),
                             '--engines', ','.join(engines)], check=False)
    if result.returncode != 0:
        sys.exit(f'library_compare: the native shims for {", ".join(engines)} did not build (see above)')
    return ['-link_arg', f'-L{folder}', '-link_arg', f'-Wl,-rpath,{folder}']


def run_repeatedly(name: str, args: argparse.Namespace) -> tuple[list[dict], bool]:
    """Run `benchmarks/compare/NAME` `--runs` times; return a `jacket bench --format json` document per run and whether
    a benchmark failed. A run goes through every library, so the libraries take turns. The shims are built once."""
    source = COMPARE / name
    if not (source / 'benches').is_dir():
        sys.exit(f'library_compare: {source}/benches does not exist')
    jacket = Path(args.jacket).resolve()
    upstream = Path(args.upstream).resolve()
    with tempfile.TemporaryDirectory(prefix=f'library-compare-{name}-') as folder:
        scratch = Path(folder).resolve()
        project = scratch / 'project'
        shutil.copytree(source, project, ignore=shutil.ignore_patterns('native'))
        natives = native_engines(project, args.libraries.split(','))
        native_flags = build_natives(source, natives, scratch / 'native-shims') if natives else []
        shims = write_shims(scratch, source)
        libpq = [Path(libpq_directory())] if uses_libpq(source) else []
        sandbox = sandbox_for(jacket, upstream, scratch, [source, *libpq], loopback=name in LOOPBACK)
        command = [str(jacket), 'bench', '--path', str(project), '--format', 'json',
                   *args.bench_arguments, '--',
                   *(['-import_dir', str(shims)] if shims else []), '-import_dir', str(upstream),
                   *[flag for directory in libpq for flag in ('-link_arg', f'-L{directory}')], *native_flags, *args.compiler_flags]
        env = native_libraries(environment(scratch))
        documents, failed = [], False
        for index in range(args.runs):
            if args.runs > 1:
                print(f'library_compare: run {index + 1} of {args.runs}', file=sys.stderr, flush=True)
            result = subprocess.run(sandbox.wrap(command), cwd=project, env=env,
                                    stdout=subprocess.PIPE, stderr=None, text=True, encoding="utf-8")
            if result.returncode not in (0, 1):
                sys.exit(f'library_compare: jacket bench exited with {result.returncode}')
            document = json.loads(result.stdout)
            collect_side_files(project, document)
            documents.append(document)
            failed |= result.returncode == 1
        return documents, failed


def collect_side_files(project: Path, document: dict) -> None:
    """A benchmark process runs in the project folder and the runner keeps only its timing record, so a
    benchmark that has more to say writes files there: `allocs-NAME.tsv` (`NAME<TAB>allocations<TAB>bytes` for one
    call, counted in a pass of its own) and `notes.txt` (what its pre-timing checks found)."""
    allocations = {}
    for path in sorted(project.glob('allocs-*.tsv')):
        name, count, size = path.read_text(encoding='utf-8').split()
        allocations[name] = {'allocs': int(count), 'bytes': int(size)}
    if allocations:
        document['allocations'] = allocations
    notes = project / 'notes.txt'
    if notes.is_file():
        document['notes'] = notes.read_text(encoding='utf-8').strip()


def write_shims(scratch: Path, source: Path) -> Path | None:
    """Modules that exist only in the scratch folder, in an import dir searched before the stdlib:
    the relaxed `Unicode` below for a benchmark that uses Rematch."""
    text = '\n'.join(path.read_text(encoding='utf-8') for path in (source / 'benches').glob('*.jai'))
    folder = scratch / 'shims'
    if 'Lunatoid--Rematch' in text:
        relaxed_unicode(folder)
    return folder if folder.exists() else None


# Rematch hands `Unicode.character_utf32_to_utf8` a string of count 0 to fill, and the stdlib's version
# asserts that the string has room for the character. The comparison measures Rematch with that
# check left out: a `Unicode` module in a scratch import dir, searched before the stdlib, is the stdlib's
# own source minus the four capacity asserts. Nothing else of it changes, except that the stdlib-internal
# `utf8-limits` module it imports (a module outside the stdlib may not import internal ones) is copied next to it.
def relaxed_unicode(folder: Path) -> None:
    module = folder / 'Unicode'
    module.mkdir(parents=True)
    for path in sorted((ROOT / 'stdlib' / 'Unicode').glob('*.jai')):
        kept = [line for line in path.read_text(encoding='utf-8').splitlines() if 'preallocated_string.count >=' not in line]
        text = '\n'.join(kept) + '\n'
        text = text.replace('#import "internal/codecs/utf8-limits";', '#import,file "utf8-limits.jai";')
        (module / path.name).write_text(text, encoding='utf-8')
    shutil.copy(ROOT / 'stdlib' / 'internal' / 'codecs' / 'utf8-limits.jai', module / 'utf8-limits.jai')


def uses_libpq(source: Path) -> bool:
    return any('libpq' in path.read_text(encoding='utf-8') for path in (source / 'benches').glob('*.jai'))


def libpq_directory() -> str:
    """The folder with libpq, which the linker searches for `-lpq` and the sandbox lets the benchmark read:
    `LIBPQ_DIR`, which is required."""
    folder = os.environ.get('LIBPQ_DIR', '')
    if not folder or not any(Path(folder).glob('libpq.*')):
        sys.exit(f'library_compare: LIBPQ_DIR must name the folder holding libpq (it is {folder or "unset"}); '
                 'for example `export LIBPQ_DIR="$(brew --prefix libpq)/lib"` or /usr/lib/x86_64-linux-gnu')
    return folder


# The fewest runs a docs table is made from.
DOC_RUNS = 10

# Comparisons that talk over the loopback interface (the sandbox allows nothing else).
LOOPBACK = {'postgres', 'http'}


def scaled(ns: float) -> str:
    for limit, unit, divisor in ((1e3, 'ns', 1), (1e6, 'us', 1e3), (1e9, 'ms', 1e6)):
        if ns < limit:
            return f'{ns / divisor:.3g} {unit}'
    return f'{ns / 1e9:.3g} s'


def throughput(result: dict) -> str:
    """MB/s from `set_bytes` (or items/s from `set_items`) of one result."""
    if result.get('mb_per_s'):
        return f"{result['mb_per_s']:.0f} MB/s"
    if result.get('items_per_s'):
        return f"{result['items_per_s']:.3g} items/s"
    return ''


def allocation_report(document: dict, libraries: list[str]) -> str:
    """Allocations (and bytes) of one call, a row per workload, a column per library."""
    rows: dict[str, dict[str, dict]] = {}
    for name, value in document.get('allocations', {}).items():
        workload, _, library = name.rpartition(SEPARATOR)
        rows.setdefault(workload, {})[library] = value
    lines = ['| Allocations per call | ' + ' | '.join(libraries) + ' |', '| --- |' + ' --- |' * len(libraries)]
    for workload, by_library in rows.items():
        cells = [f"{v['allocs']:,} ({v['bytes']:,} B)" if (v := by_library.get(library)) else 'n/a' for library in libraries]
        lines.append(f'| {workload} | ' + ' | '.join(cells) + ' |')
    return '\n'.join(lines)


def report(document: dict, libraries: list[str], per_item: bool = False, with_throughput: bool = False,
           interval: bool = True) -> str:
    """One table: a row per workload, a column per library (time per iteration with its 95% interval,
    and the ratio to the first library). `interval=False` leaves the interval out, for the docs."""
    rows: dict[str, dict[str, dict]] = {}
    for result in document['results']:
        workload, _, library = result['name'].rpartition(SEPARATOR)
        rows.setdefault(workload, {})[library] = result
    lines = ['| Workload | ' + ' | '.join(libraries) + ' |', '| --- |' + ' --- |' * len(libraries)]
    for workload, by_library in rows.items():
        base = by_library.get(libraries[0])
        cells = []
        for library in libraries:
            result = by_library.get(library)
            if result is None:
                cells.append('n/a')
                continue
            t = result['time_ns']
            items = result.get('items_per_iteration') or 0
            if per_item and items:
                t = {key: value / items for key, value in t.items()}
            cell = scaled(t['estimate'])
            if interval:
                cell += f" ({scaled(t['low'])} to {scaled(t['high'])})"
            if with_throughput and throughput(result):
                cell += f' {throughput(result)}'
            if base is not None and library != libraries[0]:
                cell += f" {result['time_ns']['estimate'] / base['time_ns']['estimate']:.2f}x"
            cells.append(cell)
        lines.append(f'| {workload} | ' + ' | '.join(cells) + ' |')
    return '\n'.join(lines)


def rows_of(document: dict) -> dict[str, dict[str, dict]]:
    """The results of one run by workload, then library."""
    rows: dict[str, dict[str, dict]] = {}
    for result in document['results']:
        workload, _, library = result['name'].rpartition(SEPARATOR)
        rows.setdefault(workload, {})[library] = result
    return rows


def ratio_cell(ratios: list[float], first: bool) -> str:
    """The cell of a ratio table for the ratios of every run; `first` is the column the others are ratios to.

        ratio_cell([2.0, 2.5, 3.0], False)   # '2.5x (2 to 3)'
    """
    if not ratios:
        return 'n/a'
    if first:
        return '1x'
    if len(ratios) == 1:
        return f'{ratios[0]:.3g}x'
    return f'{statistics.median(ratios):.3g}x ({min(ratios):.3g} to {max(ratios):.3g})'


def ratio_table(documents: list[dict], libraries: list[str], per_item: bool = False) -> str:
    """Each library's time as a ratio to the first library's in the same run: the median over the runs, then the
    lowest and highest. It holds no times, so it says nothing about the machine's speed. `n/a` where the library
    or the first library has no result for the workload. A variant of the first library is one named after it
    (`jacket_static`); when others run too, a workload that none of them has is left out, as its row compares
    nothing with them.

        ratio_table(documents, ['jacket', 'uniform'])   # '| log_parse | 1x | 12.5x (12.1 to 13) |'
    """
    runs = [rows_of(document) for document in documents]

    def time(result: dict) -> float:
        return result['time_ns']['estimate'] / (per_item and result.get('items_per_iteration') or 1)

    lines = ['| Workload | ' + ' | '.join(libraries) + ' |', '| --- |' + ' --- |' * len(libraries)]
    others = [name for name in libraries[1:] if not name.startswith(libraries[0] + '_')]
    for workload in runs[0]:
        if others and not any(name in row[workload] for row in runs for name in others):
            continue
        cells = []
        for library in libraries:
            ratios = [time(row[workload][library]) / time(row[workload][libraries[0]])
                      for row in runs if library in row[workload] and libraries[0] in row[workload]]
            cells.append(ratio_cell(ratios, library == libraries[0]))
        lines.append(f'| {workload} | ' + ' | '.join(cells) + ' |')
    return '\n'.join(lines)


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('name', help='a folder of benchmarks/compare')
    parser.add_argument('--jacket', default=str(default_jacket()), help='the jacket binary (default: the release build)')
    parser.add_argument('--upstream', default=str(ROOT / 'corpus' / 'upstream'), help='the community sources')
    parser.add_argument('--libraries', default='jacket', help='comma-separated, first is the baseline of the ratios')
    parser.add_argument('--per-item', action='store_true', help='divide each time by the items one iteration handles')
    parser.add_argument('--throughput', action='store_true', help='add MB/s (benchmarks that call set_bytes) to each cell')
    parser.add_argument('--runs', type=int, default=1, help='whole runs, one after another; the docs need at least 10')
    parser.add_argument('--json', help='also write the jacket bench documents here, a list with one per run')
    parser.add_argument('--out', help='write the Markdown table here')
    parser.add_argument('--bench-arguments', default='', help='more arguments for jacket bench, as one quoted string (a filter, --samples)')
    parser.add_argument('--compiler-flags', default='', help='more flags for jaic, as one quoted string')
    parser.add_argument('--update-docs', action='store_true',
                        help='write the table between the `<!-- bench-results:NAME -->` markers of its page in docs/extensions')
    args = parser.parse_args(argv)
    args.bench_arguments = shlex.split(args.bench_arguments)
    args.compiler_flags = shlex.split(args.compiler_flags)
    if args.update_docs and args.runs < DOC_RUNS:
        sys.exit(f'library_compare: a docs table needs --runs {DOC_RUNS} or more')
    documents, failed = run_repeatedly(args.name, args)
    if args.json:
        Path(args.json).write_text(json.dumps(documents, indent=1), encoding='utf-8')
    libraries = args.libraries.split(',')
    document = documents[-1]
    text = ratio_table(documents, libraries, args.per_item) if len(documents) > 1 else report(document, libraries, args.per_item, args.throughput)
    if document.get('allocations'):
        text += '\n\n' + allocation_report(document, libraries)
    if document.get('notes'):
        text += '\n\n```\n' + document['notes'] + '\n```'
    header = '\n'.join(f'- {k}: {v}' for k, v in machine().items())
    output = f'{header}\n\n{text}\n'
    if args.out:
        Path(args.out).write_text(output, encoding='utf-8')
    print(output)
    if args.update_docs and failed:
        sys.exit('library_compare: a benchmark failed, so the docs page was left as it was')
    if args.update_docs:
        page = update_docs(args.name, doc_table(documents, libraries, args.per_item), doc_caption(args, libraries))
        print(f'updated {page.relative_to(ROOT)}')
    return 0


def doc_table(documents: list[dict], libraries: list[str], per_item: bool = False) -> str:
    """The results as they go into the docs: the ratios over the runs, then allocations."""
    text = ratio_table(documents, libraries, per_item)
    if documents[-1].get('allocations'):
        text += '\n\n' + allocation_report(documents[-1], libraries)
    return text


def doc_caption(args: argparse.Namespace, libraries: list[str]) -> str:
    """The line under the docs table: what a cell is, machine, date, commit and the command that made it."""
    what = (f'Time as a ratio to {libraries[0]}, lower is faster: the median of {args.runs} runs, '
            'then the lowest and highest.')
    command = ['library_compare.py', args.name, '--libraries', ','.join(libraries), '--runs', str(args.runs)]
    command += ['--per-item'] if args.per_item else []
    if args.bench_arguments:
        command += ['--bench-arguments', shlex.join(args.bench_arguments)]
    return caption(what, shlex.join(command), machine())


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
