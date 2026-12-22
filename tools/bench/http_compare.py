"""Compares HTTP servers under load: `benchmarks/compare/http`.

The same JSON API (`GET /items/{id}` over a 1,000-item in-memory store) is written on each server
(`servers/*.jai`), built, started, and driven by `loadgen.jai` over the loopback interface with 1, 64
and 1024 keep-alive connections. Reports requests per second, p50/p99/p99.9 latency, and the server's
memory: resident size at rest, and per connection with 1024 idle connections held open.

The community servers are third-party and unreviewed, so the build and the run of every program
(servers and load generator) go inside `bench.sandbox.Sandbox` with the loopback-only network setting:
nothing outside this machine's loopback interface is reachable, reads are limited to the system, the
jacket install, the stdlib and the upstream sources, and writes to a scratch folder.

    python3 tools/bench/http_compare.py --out target/compare/http.md
    python3 tools/bench/http_compare.py --servers jacket --connections 1,64
    python3 tools/bench/http_compare.py --rounds 10 --update-docs   # rewrites the block in docs/extensions/http-server.md
"""
from __future__ import annotations

import argparse
import json
import shlex
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bench.doc_results import caption, update_docs
from bench.sandbox import environment
from bench.library_compare import (
    COMPARE, DOC_RUNS, ROOT, default_jacket, machine, native_libraries, ratio_cell, sandbox_for, scaled)

SERVERS = {
    'jacket': 'jacket.jai',
    'hyperserve': 'hyperserve.jai',
    'simplehttp': 'simplehttp.jai',
    'farzher': 'farzher.jai',
}

def build(jacket: Path, sandbox, project: Path, upstream: Path, source: str, exe: Path,
          env: dict[str, str]) -> str | None:
    """Compile `servers/source` (or the load generator) into `exe`; the compiler's output on failure."""
    command = [str(jacket), 'build', '-o', '-exe', str(exe), str(project / source),
               '-import_dir', str(upstream / '_modules'), '-import_dir', str(upstream)]
    result = subprocess.run(sandbox.wrap(command), cwd=project, env=env, capture_output=True, text=True, encoding="utf-8")
    return None if result.returncode == 0 and exe.exists() else (result.stdout + result.stderr)[-3000:]


def wait_listening(port: int, process: subprocess.Popen, seconds: float = 15) -> bool:
    deadline = time.time() + seconds
    while time.time() < deadline:
        if process.poll() is not None:
            return False
        try:
            with socket.create_connection(('127.0.0.1', port), timeout=0.5):
                return True
        except OSError:
            time.sleep(0.05)
    return False


def server_pid(pid: int) -> int:
    """The process of the server behind `pid`: on Linux `pid` is bwrap, and the server is its innermost child.
    Elsewhere the sandbox becomes the program, so `pid` is the server."""
    while True:
        try:
            children = Path(f'/proc/{pid}/task/{pid}/children').read_text(encoding='utf-8').split()
        except OSError:
            return pid
        if not children:
            return pid
        pid = int(children[0])


def how_it_ended(code: int) -> str:
    """How a server died, from its wrapper's exit status: bwrap reports a signal as 128 more than its number.

        how_it_ended(141)   # 'signal 13'
    """
    if code < 0:
        return f'signal {-code}'
    return f'signal {code - 128}' if code > 128 else f'exit status {code}'


def resident_kib(pid: int) -> int:
    result = subprocess.run(['ps', '-o', 'rss=', '-p', str(pid)], capture_output=True, text=True, encoding='utf-8')
    return int(result.stdout.strip() or 0)


class Sampler(threading.Thread):
    """Samples the resident size of a process until stopped. `peak` is the largest sample; `settled` the
    last one taken at least `after` seconds in (once the connections are open and quiet)."""

    def __init__(self, pid: int, after: float = 0):
        super().__init__(daemon=True)
        self.pid = pid
        self.after = after
        self.peak = 0
        self.settled = 0
        self.stop_event = threading.Event()

    def run(self):
        started = time.time()
        while not self.stop_event.is_set():
            size = resident_kib(self.pid)
            self.peak = max(self.peak, size)
            if time.time() - started >= self.after:
                self.settled = size
            self.stop_event.wait(0.2)

    def finish(self) -> 'Sampler':
        self.stop_event.set()
        self.join()
        return self


def load(sandbox, exe: Path, env: dict[str, str], port: int, connections: int, threads: int, seconds: int,
         hold_ms: int = 0, timeout: float = 120) -> dict | None:
    settings = {**env, 'BENCH_PORT': str(port), 'BENCH_CONNECTIONS': str(connections), 'BENCH_THREADS': str(threads),
                'BENCH_SECONDS': str(seconds), 'BENCH_HOLD_MS': str(hold_ms)}
    try:
        result = subprocess.run(sandbox.wrap([str(exe)]), env=settings, capture_output=True, text=True, timeout=timeout, encoding="utf-8")
    except subprocess.TimeoutExpired:
        return None
    lines = [line for line in result.stdout.splitlines() if line.startswith('{')]
    if not lines:
        return None
    document = json.loads(lines[-1])
    document['sample'] = next((line[8:] for line in result.stderr.splitlines() if line.startswith('sample: ')), '')
    for key, prefix in (('connect_why', 'first connect failure: '), ('request_why', 'first request failure: ')):
        document[key] = next((line[len(prefix):] for line in result.stderr.splitlines() if line.startswith(prefix)), '')
    return document


class Running:
    """A server program started in the sandbox. Leaving the block stops it; `crash` says how it died
    if it died on its own."""

    def __init__(self, sandbox, exe: Path, env: dict[str, str], port: int, threads: int):
        settings = {**env, 'BENCH_PORT': str(port), 'BENCH_THREADS': str(threads)}
        self.process = subprocess.Popen(sandbox.wrap([str(exe)]), env=settings,
                                        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.port = port
        self.listening = wait_listening(port, self.process)
        time.sleep(0.5)
        self.crash: str | None = None

    def __enter__(self):
        return self

    def __exit__(self, *_):
        code = self.process.poll()
        if code is not None:
            self.crash = how_it_ended(code)
        else:
            self.process.terminate()
            try:
                self.process.wait(5)
            except subprocess.TimeoutExpired:
                self.process.kill()
                self.process.wait()


def prepare(name: str, jacket: Path, upstream: Path, project: Path, scratch: Path,
            sandbox, env: dict[str, str]) -> dict:
    """Build one server. The result collects its samples; `error` is set when it does not build."""
    exe = scratch / f'server-{name}'
    failure = build(jacket, sandbox, project, upstream, f'servers/{SERVERS[name]}', exe, env)
    if failure:
        return {'name': name, 'error': f'does not build:\n{failure}'}
    return {'name': name, 'exe': exe, 'samples': {}, 'rest_kib': [], 'idle_samples': [], 'crashes': {}}


def load_round(out: dict, connections: int, args, sandbox, env: dict[str, str], loadgen: Path, port: int) -> None:
    """One run at `connections`, on a fresh server, so a server that dies under load costs one run."""
    with Running(sandbox, out['exe'], env, port, args.server_threads) as server:
        if not server.listening:
            out['error'] = 'does not start listening'
            return
        if len(out['rest_kib']) <= len(out['samples'].get(connections, [])):
            out['rest_kib'].append(resident_kib(server_pid(server.process.pid)))
        sampler = Sampler(server_pid(server.process.pid))
        sampler.start()
        result = load(sandbox, loadgen, env, port, connections, args.load_threads, args.seconds)
        peak = sampler.finish().peak
    if server.crash:
        out['crashes'].setdefault(str(connections), []).append(server.crash)
    if result is None:
        result = {'error': 'the load generator did not finish'}
    else:
        result['peak_rss_kib'] = peak
    out['samples'].setdefault(connections, []).append(result)


def idle_round(out: dict, args, sandbox, env: dict[str, str], loadgen: Path, port: int) -> None:
    """Memory per connection: 1024 connections each make a request and stay open for 4 s; the server's size
    is read in the middle of that, against its size before the first connection."""
    with Running(sandbox, out['exe'], env, port, args.server_threads) as server:
        if server.listening:
            process = server_pid(server.process.pid)
            before = resident_kib(process)
            sampler = Sampler(process, after=2.5)
            sampler.start()
            held = load(sandbox, loadgen, env, port, 1024, args.load_threads, 3, hold_ms=4000)
            sampler.finish()
            sample = {'before_kib': before, 'held_kib': sampler.settled, 'served': (held or {}).get('requests', 0)}
    # A server that died has no size to read.
    if server.crash:
        out['crashes'].setdefault('idle', []).append(server.crash)
    elif server.listening:
        out['idle_samples'].append(sample)


def summarize(out: dict) -> None:
    """The median run of each connection count (by requests/s), and of the idle measurement."""
    if 'samples' not in out:
        return
    out['runs'] = {}
    for connections, rounds in out['samples'].items():
        good = sorted((r for r in rounds if 'requests_per_second' in r), key=lambda r: r['requests_per_second'])
        out['runs'][connections] = good[len(good) // 2] if good else rounds[-1]
    if out['rest_kib']:
        out['rss_at_rest_kib'] = sorted(out['rest_kib'])[len(out['rest_kib']) // 2]
    if out['idle_samples']:
        by_size = sorted(out['idle_samples'], key=lambda s: s['held_kib'] - s['before_kib'])
        out['idle'] = by_size[len(by_size) // 2]


def report(results: list[dict], connections: list[int]) -> str:
    lines = ['| Server | Connections | Requests/s | p50 | p99 | p99.9 | Connect errors | Request errors | Timeouts |',
             '| --- | --- | --- | --- | --- | --- | --- | --- | --- |']
    for result in results:
        if 'runs' not in result:
            reason = next((line for line in result.get('error', '').splitlines() if 'error' in line), result.get('error', ''))
            lines.append(f"| {result['name']} | n/a | {reason.strip()} | | | | | | |")
            continue
        for count in connections:
            run = result['runs'].get(count, {})
            if 'requests_per_second' not in run:
                lines.append(f"| {result['name']} | {count} | {run.get('error', 'not run')} | | | | | | |")
                continue
            lines.append(f"| {result['name']} | {count} | {run['requests_per_second']:,} | {scaled(run['p50_ns'])} | "
                         f"{scaled(run['p99_ns'])} | {scaled(run['p999_ns'])} | "
                         f"{run['connect_errors']} | {run['request_errors']} | {run['connect_timeouts'] + run['request_timeouts']} |")
    lines += ['', '| Server | Resident at rest | With 1024 idle connections | Per connection |', '| --- | --- | --- | --- |']
    for result in results:
        idle = result.get('idle')
        if not idle:
            lines.append(f"| {result['name']} | n/a | n/a | n/a |")
            continue
        rest = result['rss_at_rest_kib']
        per = (idle['held_kib'] - idle['before_kib']) / 1024
        lines.append(f"| {result['name']} | {rest / 1024:.1f} MiB | {idle['held_kib'] / 1024:.1f} MiB | {per:.1f} KiB |")
    lines += notes(results)
    return '\n'.join(lines)


def ratio_report(results: list[dict], connections: list[int]) -> str:
    """The docs tables: every figure of a server as a ratio to the first server's in the same round, and no
    time or size. A round in which either server has no figure is left out."""
    names = [r['name'] for r in results]

    def row(label: str, series: list[list[float | None]]) -> str:
        cells = []
        for index, values in enumerate(series):
            ratios = [mine / base for mine, base in zip(values, series[0]) if mine and base]
            cells.append(ratio_cell(ratios, index == 0))
        return f'| {label} | ' + ' | '.join(cells) + ' |'

    lines = ['| Measure | ' + ' | '.join(names) + ' |', '| --- |' + ' --- |' * len(names)]
    for count in connections:
        for key, label in (('requests_per_second', 'requests/s'), ('p50_ns', 'p50 latency'),
                           ('p99_ns', 'p99 latency'), ('p999_ns', 'p99.9 latency')):
            series = [[run.get(key) for run in r.get('samples', {}).get(count, [])] for r in results]
            lines.append(row(f'{label}, {count} connections', series))
    lines.append(row('resident at rest', [r.get('rest_kib', []) for r in results]))
    lines.append(row('memory per idle connection',
                     [[s['held_kib'] - s['before_kib'] for s in r.get('idle_samples', [])] for r in results]))

    lines += ['', '| Server | Connections | Failed connects | Failed requests | Timeouts |',
              '| --- | --- | --- | --- | --- |']
    for result in results:
        for count in connections:
            runs = [r for r in result.get('samples', {}).get(count, []) if 'requests_per_second' in r]
            if not runs:
                lines.append(f"| {result['name']} | {count} | n/a | n/a | n/a |")
                continue
            connects = sum(r['connect_errors'] for r in runs)
            requests = sum(r['request_errors'] for r in runs)
            timeouts = sum(r['connect_timeouts'] + r['request_timeouts'] for r in runs)
            lines.append(f"| {result['name']} | {count} | {connects} | {requests} | {timeouts} |")
    for result in results:
        if 'error' in result:
            lines.append(f"\n{result['name']} {result['error'].splitlines()[0].rstrip(':')}.")
    return '\n'.join(lines + notes(results))


def notes(results: list[dict]) -> list[str]:
    """The sentences under the tables: the servers that died, and the first failure of each kind."""
    lines = []
    for result in results:
        for where, how in (result.get('crashes') or {}).items():
            what = 'with 1024 idle connections' if where == 'idle' else f'under {where} connections'
            lines.append(f"\n{result['name']} died {what} in {len(how)} run(s): {', '.join(sorted(set(how)))}.")
    for result in results:
        for count, run in (result.get('runs') or {}).items():
            for key, label in (('connect_why', 'connect'), ('request_why', 'request')):
                if run.get(key):
                    lines.append(f"\n{result['name']} at {count} connections, first failed {label}: {run[key]}")
    return lines


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--jacket', default=str(default_jacket()))
    parser.add_argument('--upstream', default=str(ROOT / 'corpus' / 'upstream'))
    parser.add_argument('--servers', default='jacket,hyperserve,simplehttp,farzher')
    parser.add_argument('--connections', default='1,64,1024')
    parser.add_argument('--seconds', type=int, default=5, help='measured time of one run (after a 1 s warm-up)')
    parser.add_argument('--rounds', type=int, default=3, help=f'runs per connection count, the servers taking turns; --update-docs needs {DOC_RUNS}')
    parser.add_argument('--server-threads', type=int, default=4, help='threads of the servers that have a setting')
    parser.add_argument('--load-threads', type=int, default=2, help='threads of the load generator')
    parser.add_argument('--port', type=int, default=18080)
    parser.add_argument('--json')
    parser.add_argument('--out')
    parser.add_argument('--update-docs', action='store_true',
                        help='write the tables between the `<!-- bench-results:http -->` markers of docs/extensions/http-server.md')
    args = parser.parse_args(argv)
    args.connections = [int(c) for c in args.connections.split(',')]
    if args.update_docs and args.rounds < DOC_RUNS:
        sys.exit(f'http_compare: --update-docs needs --rounds {DOC_RUNS} or more')

    jacket = Path(args.jacket).resolve()
    upstream = Path(args.upstream).resolve()
    names = args.servers.split(',')

    with tempfile.TemporaryDirectory(prefix='http-compare-') as folder:
        scratch = Path(folder).resolve()
        project = scratch / 'project'
        shutil.copytree(COMPARE / 'http', project)

        sandbox = sandbox_for(jacket, upstream, scratch, [COMPARE / 'http'], loopback=True)
        env = native_libraries(environment(scratch))
        loadgen = scratch / 'loadgen'
        failure = build(jacket, sandbox, project, upstream, 'loadgen.jai', loadgen, env)
        if failure:
            sys.exit(f'http_compare: the load generator does not build:\n{failure}')

        results = [prepare(name, jacket, upstream, project, scratch, sandbox, env) for name in names]
        # The servers take turns inside each round, so what changes on the machine reaches them alike.
        for index in range(args.rounds):
            print(f'  round {index + 1} of {args.rounds}', file=sys.stderr, flush=True)
            for connections in args.connections:
                for at, out in enumerate(results):
                    if 'error' not in out:
                        load_round(out, connections, args, sandbox, env, loadgen, args.port + at)
            for at, out in enumerate(results):
                if 'error' not in out:
                    idle_round(out, args, sandbox, env, loadgen, args.port + at)
        for out in results:
            summarize(out)
            out.pop('exe', None)

    if args.json:
        Path(args.json).write_text(json.dumps(results, indent=1), encoding='utf-8')
    header = '\n'.join(f'- {k}: {v}' for k, v in machine().items())
    text = f'{header}\n\n{report(results, args.connections)}\n'
    if args.out:
        Path(args.out).write_text(text, encoding='utf-8')
    print(text)
    if args.update_docs:
        command = ['http_compare.py', '--servers', args.servers, '--connections', ','.join(map(str, args.connections))]
        command += ['--rounds', str(args.rounds)]
        what = (f'Ratios to {names[0]}: requests/s higher is better, latency and memory lower. The median of '
                f'{args.rounds} rounds of {args.seconds} s over loopback, then the lowest and highest; '
                f'{args.server_threads} server threads, {args.load_threads} load threads.')
        page = update_docs('http', ratio_report(results, args.connections), caption(what, shlex.join(command), machine()))
        print(f'updated {page.relative_to(ROOT)}')
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
