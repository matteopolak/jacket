#!/usr/bin/env python3
r"""Typing in a procedure body of a generated program, as an editor does: after each keystroke it asks for the
requests an editor sends while the user types. Checks that the language server rechecks only the edited
body (no compile of the program starts while typing) and that its peak memory stays within a budget per
thousand lines. Counts and memory, not wall time, are checked: shared runners make times noisy. The
request times are printed for reading.

  PYTHONPATH=tools JAIC_STDLIB=$PWD/stdlib python3 tools/bench/lsp_typing.py \
    --server target/release/jailsp 3000 25000 60000x12
"""
from __future__ import annotations

import argparse
import statistics
import sys
import tempfile
import time
from pathlib import Path

from bench.lsp_client import Client, capabilities, file_uri
from bench.lsp_workloads import GeneratedWorkspace

# A line benchgen writes at the top of most procedure bodies. Digits typed before its `0` keep the
# program valid while changing what the body computes.
BODY_LINE = '    local_acc := 0;'
REQUESTS = (
    ('folding', 'textDocument/foldingRange'),
    ('hover', 'textDocument/hover'),
    ('inlay', 'textDocument/inlayHint'),
    ('tokens', 'textDocument/semanticTokens/range'),
    ('completion', 'textDocument/completion'),
    ('symbols', 'textDocument/documentSymbol'),
)


def workspace(spec: str) -> GeneratedWorkspace:
    lines, _, files = spec.partition('x')
    return GeneratedWorkspace(f'typing-{spec}', int(lines), int(files or 1))


def compiles(client: Client, timeout: float) -> int:
    return client.request('jai/stats', None, timeout)[1]['result']['compiles']


def settle(client: Client, timeout: float) -> int:
    """The compile count once it has stopped moving: the opening check and the work after it are done."""
    count = compiles(client, timeout)
    while True:
        time.sleep(2)
        now = compiles(client, timeout)
        if now == count:
            return count
        count = now


def run(server: str, spec: str, keys: int, timeout: float) -> dict:
    with tempfile.TemporaryDirectory() as scratch:
        prepared = workspace(spec).prepare(Path(scratch))
        text = prepared.document.read_text(encoding='utf-8')
        lines = text.splitlines()
        row = next(i for i in range(len(lines) // 2, len(lines)) if lines[i] == BODY_LINE)
        column = BODY_LINE.index('0')
        uri = file_uri(prepared.document)
        document = {'textDocument': {'uri': uri}}
        around = {'start': {'line': max(row - 40, 0), 'character': 0}, 'end': {'line': row + 40, 'character': 0}}
        params = {
            'textDocument/foldingRange': document,
            'textDocument/hover': {**document, 'position': {'line': row, 'character': 6}},
            'textDocument/inlayHint': {**document, 'range': around},
            'textDocument/semanticTokens/range': {**document, 'range': around},
            'textDocument/completion': {**document, 'position': {'line': row, 'character': 6}},
            'textDocument/documentSymbol': document,
        }
        client = Client([server], cwd=prepared.workspace)
        try:
            client.request('initialize', {
                'processId': None,
                'rootUri': file_uri(prepared.workspace),
                'capabilities': capabilities(True),
                'initializationOptions': {'indexing': 'all'},
                'workspaceFolders': [{'uri': file_uri(prepared.workspace), 'name': 'typing'}],
            }, timeout)
            client.notify('initialized', {})
            client.notify('textDocument/didOpen',
                          {'textDocument': {'uri': uri, 'languageId': 'jai', 'version': 1, 'text': text}})
            # Inlay hints wait for the document's check.
            client.request('textDocument/inlayHint', params['textDocument/inlayHint'], timeout)
            before = settle(client, timeout)
            times: dict[str, list[float]] = {name: [] for name, _ in REQUESTS}

            for version in range(2, keys + 2):
                at = {'line': row, 'character': column}
                client.notify('textDocument/didChange', {
                    'textDocument': {'uri': uri, 'version': version},
                    'contentChanges': [{'range': {'start': at, 'end': at}, 'text': '1'}],
                })
                for name, method in REQUESTS:
                    times[name].append(client.request(method, params[method], timeout)[0] * 1000)

            during = compiles(client, timeout) - before
        finally:
            peak = client.finish(True)

    return {'lines': workspace(spec).lines, 'compiles': during, 'peak': peak or 0.0, 'times': times}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    parser.add_argument('workspaces', nargs='+', metavar='LINES[xFILES]',
                        help='generated programs to type in: total lines, and the files they are split over')
    parser.add_argument('--server', required=True, help='the jailsp executable')
    parser.add_argument('--keys', type=int, default=20, help='keystrokes typed (default: %(default)s)')
    parser.add_argument('--mib-per-kloc', type=float, default=0,
                        help='fail when peak memory passes this many MiB per thousand lines, over --base-mib')
    parser.add_argument('--base-mib', type=float, default=0, help='memory allowed before --mib-per-kloc')
    parser.add_argument('--timeout', type=float, default=600, help='seconds to wait for one answer')
    args = parser.parse_args()
    failed = []

    print(f"{'program':>12} {'compiles':>8} {'peak MiB':>9}  request p50 / max ms")
    for spec in args.workspaces:
        result = run(str(Path(args.server).resolve()), spec, args.keys, args.timeout)
        times = '  '.join(f'{name} {statistics.median(ts):.1f}/{max(ts):.1f}' for name, ts in result['times'].items())
        print(f"{spec:>12} {result['compiles']:>8} {result['peak']:>9.0f}  {times}")
        if result['compiles']:
            failed.append(f'{spec}: typing in a body compiled the program {result["compiles"]} times')
        budget = args.base_mib + args.mib_per_kloc * result['lines'] / 1000
        if args.mib_per_kloc and result['peak'] > budget:
            failed.append(f'{spec}: peak memory {result["peak"]:.0f} MiB is over the budget of {budget:.0f} MiB')

    for failure in failed:
        print(failure, file=sys.stderr)
    return 1 if failed else 0


if __name__ == '__main__':
    sys.exit(main())
