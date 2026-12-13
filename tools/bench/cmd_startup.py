"""`startup`: a language server's first minute on a multi-entry project (issue 101), as Zed and VS Code start it.

The project is generated (`startup_workspace.py`). Each client starts a fresh server, opens the first
program's middle part and a small file next to it, and sends what that editor sends at once: Zed pulls
document and workspace diagnostics in the same batch as its outline and folding requests, VS Code waits
for pushed diagnostics. While the server indexes, a ping (a folding-range request on the small file)
goes out every `--ping-ms`, as scrolling and cursor moves would, and a hover every `--hover-every`
seconds. The run measures:

- when the outline (documentSymbol), folding ranges and the first hover answer;
- when the first hover is typed (answered from a compile) and when the seeded type error is reported;
- when indexing ends (the `$/progress` end) and how long pings wait meanwhile (p50, p99, max);
- the server's refresh requests and, from `jai/stats`, the compiles it started, how many it threw away
  half done and the seconds in each: counts that do not depend on the machine, for `--max-*` gates.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import sys
import tempfile
import threading
import time
from pathlib import Path

from bench import common
from bench.lsp_client import Client, MemoryLimit, ServerExited, Timeout, capabilities, file_uri
from bench.results import ROOT
from bench.startup_workspace import ERROR_NAME, Project, Shape, generate
from bench.stats import percentile
from repo_output import output_dir
from toolkit.lsp import FrameError

CLIENTS = {'zed': True, 'vscode': False}  # name: pulls diagnostics
REFRESHES = ('workspace/diagnostic/refresh', 'workspace/semanticTokens/refresh', 'workspace/inlayHint/refresh',
             'workspace/codeLens/refresh')


def add_arguments(parser: argparse.ArgumentParser) -> None:
    parser.add_argument('--server', default=str(common.default_binary('jailsp')),
                        help='the language server command (default: jailsp from the build tree)')
    parser.add_argument('--client', default='zed,vscode', help='comma-separated: zed (pull), vscode (push)')
    shape = Shape()
    parser.add_argument('--entries', type=int, default=shape.entries, help='programs in jacket.toml (default: %(default)s)')
    parser.add_argument('--lines', type=int, default=shape.lines, help='lines per program (default: %(default)s)')
    parser.add_argument('--files', type=int, default=shape.files, help='files per program (default: %(default)s)')
    parser.add_argument('--tests', type=int, default=shape.tests, help='test programs under tests/ (default: %(default)s)')
    parser.add_argument('--test-lines', type=int, default=shape.test_lines, help='lines per test (default: %(default)s)')
    parser.add_argument('--ping-ms', type=float, default=100,
                        help='interval of the main-loop pings, 0 for none (default: %(default)s)')
    parser.add_argument('--hover-every', type=float, default=1, help='seconds between hovers (default: %(default)s)')
    parser.add_argument('--timeout', type=float, default=600, help='seconds before the run gives up (default: %(default)s)')
    parser.add_argument('--settle', type=float, default=2, help='seconds to wait after indexing ends (default: %(default)s)')
    parser.add_argument('--max-rss', type=float, default=12288, help='MiB of server RSS at which the run is abandoned')
    parser.add_argument('--max-compiles', type=int, default=0, help='fail when a client\'s run starts more compiles')
    parser.add_argument('--max-interrupted', type=int, default=-1, help='fail when more compiles are thrown away')
    parser.add_argument('--max-refreshes', type=int, default=0, help='fail when the server sends more refresh requests')
    parser.add_argument('--max-outline', type=float, default=0, help='fail when the outline takes longer (seconds)')
    parser.add_argument('--max-ping-p99', type=float, default=0, help='fail when the ping p99 passes this (ms)')
    parser.add_argument('--keep', action='store_true', help='keep the generated project')
    parser.add_argument('--out', type=Path, default=output_dir('bench', 'startup.json'), help='JSON results (default: %(default)s)')


def document_item(path: Path) -> dict:
    return {'uri': file_uri(path), 'languageId': 'jai', 'version': 1, 'text': path.read_text(encoding='utf-8')}


def hover_target(text: str) -> tuple[str, dict]:
    """A local variable declared in a procedure body, and the position of its name."""
    for number, line in enumerate(text.splitlines()):
        match = re.match(r'(\s+)([a-z_][a-z0-9_]*) := ', line)
        if match:
            return match.group(2), {'line': number, 'character': len(match.group(1))}
    raise SystemExit('the document has no local variable to hover')


def hover_text(result) -> str:
    if not result:
        return ''
    contents = result.get('contents')
    if isinstance(contents, dict):
        return contents.get('value', '')
    if isinstance(contents, list):
        return '\n'.join(c.get('value', '') if isinstance(c, dict) else str(c) for c in contents)
    return str(contents or '')


class Failure(Exception):
    pass


class Run:
    """One client's startup against a fresh server."""

    def __init__(self, args: argparse.Namespace, project: Project, client_name: str):
        self.args = args
        self.project = project
        self.name = client_name
        self.pull = CLIENTS[client_name]
        self.client = Client(common.split_command(args.server), cwd=project.root, max_rss_mib=args.max_rss)
        self.document = document_item(project.document)
        self.small = document_item(project.small)
        lines = self.document['text'].splitlines()
        self.error_line = max(i for i, line in enumerate(lines) if ERROR_NAME in line)
        self.hover_name, self.hover_position = hover_target(self.document['text'])
        self.times: dict[str, float] = {}
        self.pings: list[float] = []
        self.stop = threading.Event()
        self.ping_failure: str | None = None

    # --------------------------------------------------------------------------------- helpers

    def since(self, stamp: float) -> float:
        return round(stamp - self.start, 3)

    def mark(self, key: str, stamp: float) -> None:
        self.times.setdefault(key, self.since(stamp))

    def has_error(self, items: list[dict]) -> bool:
        return any(d.get('range', {}).get('start', {}).get('line') == self.error_line and d.get('severity', 1) == 1
                   for d in items or [])

    def typed(self, text: str) -> bool:
        return re.search(rf'\b{self.hover_name}\s*:\s*[^=\s]', text) is not None

    def ping_loop(self) -> None:
        interval = self.args.ping_ms / 1000
        params = {'textDocument': {'uri': self.small['uri']}}
        while not self.stop.is_set():
            began = time.perf_counter()
            try:
                seconds, response = self.client.request('textDocument/foldingRange', params, self.args.timeout)
            except (Timeout, ServerExited, MemoryLimit) as error:
                self.ping_failure = f'ping: {error}'
                return
            if 'error' in response:
                self.ping_failure = f"ping answered an error: {response['error']}"
                return
            self.pings.append(seconds)
            self.stop.wait(max(0.0, interval - (time.perf_counter() - began)))

    # ------------------------------------------------------------------------------------- run

    def initialize(self) -> None:
        caps = capabilities(self.pull)
        caps['window'] = {'workDoneProgress': True}
        uri = file_uri(self.project.root)
        _, response = self.client.request('initialize', {
            'processId': None, 'clientInfo': {'name': f'jacket-startup-{self.name}'}, 'rootUri': uri,
            'workspaceFolders': [{'uri': uri, 'name': self.project.root.name}], 'capabilities': caps,
            'initializationOptions': {'indexing': 'all'}},
            self.args.timeout)
        if 'error' in response:
            raise Failure(f"initialize: {response['error']}")
        self.client.notify('initialized')

    def opening_batch(self) -> list[tuple[str, dict, bool]]:
        doc = {'textDocument': {'uri': self.document['uri']}}
        batch = [('textDocument/didOpen', {'textDocument': self.document}, False),
                 ('textDocument/didOpen', {'textDocument': self.small}, False)]
        if self.pull:
            batch += [('textDocument/diagnostic', doc, True),
                      ('workspace/diagnostic', {'previousResultIds': []}, True)]
        batch += [('textDocument/documentSymbol', doc, True),
                  ('textDocument/foldingRange', doc, True),
                  ('textDocument/hover', {**doc, 'position': self.hover_position}, True)]
        return batch

    def pull_again(self) -> dict[int, str]:
        doc = {'textDocument': {'uri': self.document['uri']}}
        _, ids = self.client.send_batch([('textDocument/diagnostic', doc, True),
                                         ('workspace/diagnostic', {'previousResultIds': []}, True)])
        return {ids[0]: 'pull', ids[1]: 'workspace'}

    def run(self) -> dict:
        self.initialize()
        self.start, ids = self.client.send_batch(self.opening_batch())
        names = [m for m, _, request in self.opening_batch() if request]
        keys = {'textDocument/diagnostic': 'pull', 'workspace/diagnostic': 'workspace',
                'textDocument/documentSymbol': 'outline', 'textDocument/foldingRange': 'folding',
                'textDocument/hover': 'hover'}
        waiting = {i: keys[m] for i, m in zip([i for i in ids if i is not None], names)}
        pinger = threading.Thread(target=self.ping_loop, daemon=True) if self.args.ping_ms > 0 else None
        if pinger:
            pinger.start()
        deadline = self.start + self.args.timeout
        hover_id: int | None = None
        next_hover = self.start + self.args.hover_every
        seen_notifications = seen_requests = 0
        refreshes = {method: 0 for method in REFRESHES}
        indexed = False
        while True:
            now = time.perf_counter()
            if now > deadline:
                raise Timeout(f'not done after {self.args.timeout:g} s: {self.missing()}')
            if self.ping_failure:
                raise Failure(self.ping_failure)
            self.client.check_memory()
            with self.client.condition:
                if self.client.closed:
                    raise ServerExited(self.client.tail())
                answered = {i: self.client.responses.pop(i) for i in list(waiting) if i in self.client.responses}
                if hover_id is not None and hover_id in self.client.responses:
                    answered[hover_id] = self.client.responses.pop(hover_id)
                notifications = self.client.notifications[seen_notifications:]
                seen_notifications = len(self.client.notifications)
                requests = self.client.server_requests[seen_requests:]
                seen_requests = len(self.client.server_requests)
            for number, (stamp, response) in answered.items():
                if 'error' in response and response['error'].get('code') not in (-32800, -32801, -32802):
                    raise Failure(f"{waiting.get(number, 'hover')}: {response['error']}")
                result = response.get('result')
                if number == hover_id:
                    hover_id = None
                    self.mark('hover', stamp)
                    if self.typed(hover_text(result)):
                        self.mark('typed_hover', stamp)
                    continue
                key = waiting.pop(number)
                self.mark(key, stamp)
                if key == 'hover':
                    if self.typed(hover_text(result)):
                        self.mark('typed_hover', stamp)
                elif key == 'pull' and result and self.has_error(result.get('items')):
                    self.mark('error', stamp)
                elif key == 'workspace' and result:
                    for report in result.get('items') or []:
                        if report.get('uri') == self.document['uri'] and self.has_error(report.get('items')):
                            self.mark('error', stamp)
            for stamp, message in notifications:
                method = message.get('method')
                params = message.get('params') or {}
                if method == 'textDocument/publishDiagnostics' and params.get('uri') == self.document['uri']:
                    self.mark('first_publish', stamp)
                    if self.has_error(params.get('diagnostics')):
                        self.mark('error', stamp)
                elif method == '$/progress':
                    kind = (params.get('value') or {}).get('kind')
                    if kind == 'begin':
                        self.mark('index_begin', stamp)
                    elif kind == 'end':
                        self.times['indexed'] = self.since(stamp)
                        indexed = True
            for stamp, message in requests:
                method = message.get('method')
                if method in refreshes:
                    refreshes[method] += 1
                if method == 'workspace/diagnostic/refresh' and self.pull:
                    waiting.update(self.pull_again())
            if hover_id is None and now >= next_hover and 'typed_hover' not in self.times:
                hover_id, _ = self.client.send_request('textDocument/hover', {
                    'textDocument': {'uri': self.document['uri']}, 'position': self.hover_position})
                next_hover = now + self.args.hover_every
            done = (indexed and 'error' in self.times and 'typed_hover' in self.times
                    and not any(key in ('outline', 'folding') for key in waiting.values()))
            if done:
                break
            with self.client.condition:
                self.client.condition.wait(0.02)
        time.sleep(self.args.settle)
        self.stop.set()
        if pinger:
            pinger.join(self.args.timeout)
        _, response = self.client.request('jai/stats', None, 60)
        stats = response.get('result') if 'error' not in response else None
        with self.client.condition:
            for _, message in self.client.server_requests[seen_requests:]:
                if message.get('method') in refreshes:
                    refreshes[message['method']] += 1
        return {'stats': stats, 'refreshes': refreshes}

    def missing(self) -> str:
        wanted = ['outline', 'folding', 'hover', 'typed_hover', 'error', 'indexed']
        return 'waiting for ' + ', '.join(k for k in wanted if k not in self.times)

    def ping_summary(self) -> dict | None:
        if not self.pings:
            return None
        ms = [p * 1000 for p in self.pings]
        return {'count': len(ms), 'p50_ms': round(percentile(ms, 0.5), 2), 'p99_ms': round(percentile(ms, 0.99), 2),
                'max_ms': round(max(ms), 2)}


def run_client(args: argparse.Namespace, project: Project, name: str) -> dict:
    run = Run(args, project, name)
    failure = None
    extra: dict = {}
    try:
        extra = run.run()
    except (Failure, FrameError, ServerExited, Timeout, MemoryLimit) as error:
        failure = str(error) or type(error).__name__
        # What the server did before the run gave up says why.
        try:
            _, response = run.client.request('jai/stats', None, 30)
            extra = {'stats': response.get('result')}
        except (FrameError, ServerExited, Timeout, MemoryLimit):
            pass
    finally:
        run.stop.set()
    peak = run.client.finish(graceful=failure is None)
    return {'client': name, 'diagnostics': 'pull' if run.pull else 'push', 'times': run.times,
            'pings': run.ping_summary(), 'peak_rss_mib': round(peak, 1) if peak else None, **extra,
            'failure': failure}


def gate(args: argparse.Namespace, result: dict) -> list[str]:
    problems = []
    stats = result.get('stats') or {}
    refreshes = sum((result.get('refreshes') or {}).values())
    if args.max_compiles and stats.get('compiles', 0) > args.max_compiles:
        problems.append(f"{stats['compiles']} compiles started (limit {args.max_compiles})")
    if args.max_interrupted >= 0 and stats.get('interrupted', 0) > args.max_interrupted:
        problems.append(f"{stats['interrupted']} compiles thrown away (limit {args.max_interrupted})")
    if args.max_refreshes and refreshes > args.max_refreshes:
        problems.append(f'{refreshes} refresh requests (limit {args.max_refreshes})')
    outline = result['times'].get('outline')
    if args.max_outline and (outline is None or outline > args.max_outline):
        problems.append(f'outline after {outline} s (limit {args.max_outline:g})')
    pings = result.get('pings')
    if args.max_ping_p99 and pings and pings['p99_ms'] > args.max_ping_p99:
        problems.append(f"ping p99 {pings['p99_ms']} ms (limit {args.max_ping_p99:g})")
    return problems


def seconds(value) -> str:
    return '-' if value is None else f'{value:.2f}'


def render(report: dict) -> str:
    shape = report['shape']
    lines = [f"startup: {shape['entries']} programs of {shape['lines']} lines, {shape['tests']} tests, "
             f"{report['sources']} files; pings every {report['ping_ms']:g} ms", '']
    header = ['client', 'outline', 'folding', 'hover', 'typed hover', 'error', 'indexed', 'ping p50/p99/max ms',
              'compiles (thrown away)', 'compile s (thrown away)', 'refreshes', 'peak MiB']
    rows = []
    for r in report['results']:
        t = r['times']
        p = r.get('pings')
        s = r.get('stats') or {}
        rows.append([
            r['client'], seconds(t.get('outline')), seconds(t.get('folding')), seconds(t.get('hover')),
            seconds(t.get('typed_hover')), seconds(t.get('error')), seconds(t.get('indexed')),
            f"{p['p50_ms']}/{p['p99_ms']}/{p['max_ms']}" if p else '-',
            f"{s['compiles']} ({s['interrupted']})" if s else '-',
            f"{s['compileSeconds']:.1f} ({s['interruptedSeconds']:.1f})" if s else '-',
            str(sum((r.get('refreshes') or {}).values())), seconds(r.get('peak_rss_mib')),
        ])
    lines.append(common.table(header, rows))
    for r in report['results']:
        if r['failure']:
            lines.append(f"{r['client']}: FAILED: {r['failure']}")
        for problem in r.get('gate', []):
            lines.append(f"{r['client']}: over the limit: {problem}")
    return '\n'.join(lines)


def run(args: argparse.Namespace) -> int:
    command = common.split_command(args.server)
    if not shutil.which(command[0]) and not Path(command[0]).exists():
        sys.exit(f'{command[0]} not found; build it with cargo build --release -p jai-language-server or pass --server')
    clients = [c.strip() for c in args.client.split(',') if c.strip()]
    unknown = [c for c in clients if c not in CLIENTS]
    if unknown:
        sys.exit(f'--client: unknown {unknown}; choose from {list(CLIENTS)}')
    os.environ.setdefault('JAIC_STDLIB', str(ROOT / 'stdlib'))
    shape = Shape(args.entries, args.lines, args.files, args.tests, args.test_lines)
    scratch = Path(tempfile.mkdtemp(prefix='bench-startup-'))
    try:
        project = generate(scratch / 'project', shape)
        results = []
        for name in clients:
            common.print_progress(name, 'starting')
            result = run_client(args, project, name)
            result['gate'] = gate(args, result)
            common.print_progress(name, json.dumps(result['times']))
            results.append(result)
    finally:
        if args.keep:
            print(f'project kept at {scratch}', file=sys.stderr)
        else:
            shutil.rmtree(scratch, ignore_errors=True)
    report = {'shape': shape.__dict__, 'sources': project.sources, 'ping_ms': args.ping_ms,
              'server': args.server, 'results': results}
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, indent=1), encoding='utf-8')
    markdown = render(report)
    args.out.with_suffix('.md').write_text(markdown + '\n', encoding='utf-8')
    print(markdown)
    print(f'wrote {args.out}', file=sys.stderr)
    return 1 if any(r['failure'] or r['gate'] for r in results) else 0
