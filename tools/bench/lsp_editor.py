#!/usr/bin/env python3
r"""An editor session on a generated program, timed request by request.

It opens a file, types in a procedure body, changes a procedure's result type, saves, and uses hover, inlay hints,
completion, definition, references, rename and the rest as an editor asks for them, then prints each action's
median, 95th and 99th percentile and slowest answer (for a person to read; no limit is checked on them), and how long after an edit the errors, lints and
hints it changed are all current. It checks that typing in a body starts no compile of
the program and that peak memory stays within a budget per thousand lines, and that no navigation request
(hover, definition, references, ...) compiles a program or replaces a body: the work per request, which does not
depend on the machine, is what is checked, not the milliseconds.

  JAIC_STDLIB=$PWD/stdlib python3 tools/bench/lsp_editor.py \
    --server target/release/jailsp 25000x6 150000x36

`tools/bench/lsp_editor.py` works in generated programs as an editor does: it opens a file, types in a procedure body and asks after each keystroke for what an editor asks (inlay hints, semantic tokens, folding, symbols, code actions, highlights, hover, definition), changes a local's type (adding or removing a lint) and a procedure's result type, writes an unknown name and then a half-written statement into a body and takes each out, saves, and uses hover, definition, references, highlights, rename, signature help, completion and workspace symbols. For each edit it times how long until what the editor shows is current: the inlay hints, the published lints and errors, and all of them together. It prints the server's memory idle, while typing and at its peak, and each action's median, 95th and 99th percentile and slowest answer, which are for a person to read: no limit is checked on a time, because it follows the machine and its load. What is checked is the work the server does, from the counters `jai/stats` reports (`compiles`, programs compiled, and `bodies`, procedure bodies replaced in a kept compile). It fails when any compile of the program starts while typing, since an edit inside one body rechecks only that body, when a navigation request (hover, definition, references, highlights, rename, signature help, workspace symbols) answers nothing or compiles a program or replaces a body, since a question changes no text, or when the server's peak memory passes `--base-mib` plus `--mib-per-kloc` for each thousand lines.

CI runs it on the debug `jailsp` over 3,000 lines, 25,000 lines and 60,000 lines in 12 files. The performance gate's editor job runs it on the release `jailsp` over 25,000 lines in 6 files and 150,000 lines in 36, and writes the tables, times and work counts, to the job summary. The same checks apply in both. Run it by hand on any machine; the times in the tables are only comparable on one machine, and the counts on every machine:

```sh
cargo build --release -p jai-language-server --bin jailsp
python3 tools/bench/lsp_editor.py --server target/release/jailsp 25000x6 150000x36
```

CI's debug run:

```sh
cargo build -p jai-language-server --bin jailsp
python3 tools/bench/lsp_editor.py --server target/debug/jailsp \
  --rounds 2 --base-mib 350 --mib-per-kloc 12 3000 25000 60000x12
```
"""
from __future__ import annotations

import argparse
import statistics
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bench.lsp_client import Client, capabilities, file_uri
from bench.lsp_positions import insert_edit, pick_positions, replace_edit
from bench.lsp_workloads import GeneratedWorkspace

# A line benchgen writes at the top of most procedure bodies. Digits typed before its `0` keep the
# program valid while changing what the body computes.
BODY_LINE = '    local_acc := 0;'
# What the session adds to the program: a procedure whose result type it changes, a call to it in the
# document and in another file, and a local whose type it changes by editing the body.
PROBE = 'editor_result :: () -> s64 { return 1; }'
CALL = '    editor_call := editor_result();'
LOCAL = '    editor_local := 1;'
# A line the `self_assignment` lint reports, and a name no scope has: a body edit that adds a lint, and one that adds an
# error.
SELF = '\n    editor_local = editor_local;'
MISSING = 'editor_missing'
HALF = '\n    editor_local = ;'

ACTIONS = {
    'open': 'didOpen until inlay hints show types',
    'keystroke hints': 'inlay hints of the visible lines, after a keystroke',
    'keystroke tokens': 'semantic tokens of the visible lines, after a keystroke',
    'keystroke folding': 'folding ranges, after a keystroke',
    'keystroke symbols': 'document symbols, after a keystroke',
    'keystroke actions': 'code actions at the cursor, after a keystroke',
    'keystroke highlight': 'highlights at the cursor, after a keystroke',
    'keystroke hover': 'hover in the visible lines, after a keystroke',
    'keystroke definition': 'go to definition in the visible lines, after a keystroke',
    'body edit': "a local's type changed in a body, until its inlay hint shows the new type",
    'body edit lints': 'the same edit adding or removing a lint, until the published diagnostics show it',
    'body edit, all current': 'the same edit, until its hint and its lint both show',
    'body edit errors': 'a name no scope has written into a body or taken out, until the published errors show it',
    'body syntax error': 'a half-written statement typed into a body or taken out, until the published errors show it',
    'signature edit': "a result type changed, until the inlay hint of a call in the same file shows it",
    'signature edit, other file': 'the same, for a call in another open file',
    'signature edit, all current': 'the same, until the hints of both calls show it',
    'save hover': 'hover just after didSave',
    'hover': 'hover',
    'definition': 'go to definition',
    'references': 'references to a procedure, across the workspace',
    'highlight': 'highlights of a name',
    'prepare rename': 'prepare rename',
    'rename': 'rename a procedure across the workspace',
    'signature help': 'signature help in a call',
    'completion member': 'completion after `.`',
    'completion name': 'completion of a name typed in a body',
    'workspace symbols': 'workspace symbols',
}


class Editor:
    """The documents the session has open and the requests it sends about them."""

    def __init__(self, client: Client, timeout: float):
        self.client = client
        self.timeout = timeout
        self.texts: dict[Path, str] = {}
        self.versions: dict[Path, int] = {}

    def open(self, path: Path) -> float:
        self.texts[path] = path.read_text(encoding='utf-8')
        self.versions[path] = 1
        return self.client.notify('textDocument/didOpen', {'textDocument': {
            'uri': file_uri(path), 'languageId': 'jai', 'version': 1, 'text': self.texts[path]}})

    def change(self, path: Path, edit: dict, text: str) -> float:
        self.texts[path] = text
        self.versions[path] += 1
        return self.client.notify('textDocument/didChange', {
            'textDocument': {'uri': file_uri(path), 'version': self.versions[path]}, 'contentChanges': [edit]})

    def replace(self, path: Path, old: str, new: str) -> float:
        """Replaces the first `old` in the document with `new`; the time the change was sent."""
        text = self.texts[path]
        at = text.index(old)
        first, last = position(text, at), position(text, at + len(old))
        return self.change(path, replace_edit(*first, *last, new), text[:at] + new + text[at + len(old):])

    def request(self, method: str, params: dict) -> tuple[float, object]:
        """(milliseconds until the answer, its result)."""
        seconds, response = self.client.request(method, params, self.timeout)
        if 'error' in response:
            raise RuntimeError(f"{method}: {response['error'].get('message')}")
        return seconds * 1000, response.get('result')

    def hints(self, path: Path, line: int) -> str:
        _, result = self.request('textDocument/inlayHint', {
            'textDocument': {'uri': file_uri(path)},
            'range': {'start': {'line': line, 'character': 0}, 'end': {'line': line + 1, 'character': 0}}})
        return ' '.join(h['label'] if isinstance(h['label'], str) else ''.join(p['value'] for p in h['label'])
                        for h in result or [])

    def until_diagnostics(self, path: Path, shows, start: float, since: int) -> float:
        """Milliseconds from `start` until diagnostics of `path` published after notification `since` satisfy `shows`."""
        client, uri = self.client, file_uri(path)
        deadline = time.perf_counter() + self.timeout
        with client.condition:
            while True:
                for stamp, message in client.notifications[since:]:
                    params = message.get('params') or {}
                    if message.get('method') == 'textDocument/publishDiagnostics' and params.get('uri') == uri \
                            and shows(params.get('diagnostics') or []):
                        return (stamp - start) * 1000
                since = len(client.notifications)
                left = deadline - time.perf_counter()
                if left <= 0:
                    raise RuntimeError(f'diagnostics of {path.name} not current within {self.timeout:g} s')
                client.condition.wait(min(left, 0.5))

    def until_hint(self, path: Path, needle: str, want: str, start: float) -> float:
        """Milliseconds from `start` until the inlay hints of the line holding `needle` show `want`."""
        line = self.texts[path][:self.texts[path].index(needle)].count('\n')
        while want not in self.hints(path, line):
            if time.perf_counter() - start > self.timeout:
                raise RuntimeError(f'no {want!r} hint on line {line + 1} within {self.timeout:g} s')
        return (time.perf_counter() - start) * 1000


def position(text: str, at: int) -> tuple[int, int]:
    """The LSP line and UTF-16 column of byte `at` of ASCII `text`."""
    line = text.count('\n', 0, at)
    return line, at - (text.rfind('\n', 0, at) + 1)


def add_probe(document: Path, other: Path | None) -> None:
    """Puts the probe procedure in `document`, and a call of it into a body of `document` and of `other`."""
    for path, lines in ((document, f'\n{CALL}\n{LOCAL}'), (other, f'\n{CALL}')):
        if path is None:
            continue
        text = path.read_text(encoding='utf-8')
        at = text.index(BODY_LINE) + len(BODY_LINE)
        text = text[:at] + lines + text[at:]
        path.write_text(text + (f'\n{PROBE}\n' if path == document else ''), encoding='utf-8')


def compiles(editor: Editor) -> int:
    return editor.request('jai/stats', None)[1]['compiles']


def work(editor: Editor) -> tuple[int, int]:
    """(programs compiled, procedure bodies replaced) so far: what the server did, whatever the machine's speed."""
    stats = editor.request('jai/stats', None)[1]
    return stats['compiles'], stats['bodies']


def settle(editor: Editor, steady: int = 1) -> tuple[int, int]:
    """What `work` reports once it has stopped moving for `steady` checks two seconds apart: the opening check, the
    edits' background work and the compiles after them are done, so nothing that lands later is counted as a
    request's."""
    seen = work(editor)
    held = 0
    for _ in range(300):
        time.sleep(2)
        now = work(editor)
        held = held + 1 if now == seen else 0
        if held >= steady:
            return now
        seen = now
    raise RuntimeError('the server never stopped working')


def run(server: str, spec: str, keys: int, rounds: int, timeout: float) -> dict:
    lines, _, files = spec.partition('x')
    program = GeneratedWorkspace(spec, int(lines), int(files or 1))
    times: dict[str, list[float]] = {name: [] for name in ACTIONS}
    asked: dict[str, tuple[int, int]] = {}

    with tempfile.TemporaryDirectory() as scratch:
        prepared = program.prepare(Path(scratch))
        doc, other = prepared.document, prepared.watch_file
        add_probe(doc, other)
        client = Client([server], cwd=prepared.workspace)
        editor = Editor(client, timeout)
        try:
            editor.request('initialize', {
                'processId': None,
                'rootUri': file_uri(prepared.workspace),
                'capabilities': capabilities(False),
                'initializationOptions': {'indexing': 'all'},
                'workspaceFolders': [{'uri': file_uri(prepared.workspace), 'name': 'editor'}],
            })
            client.notify('initialized', {})
            opened = editor.open(doc)
            times['open'].append(editor.until_hint(doc, LOCAL, 's64', opened))
            if other:
                editor.open(other)
                editor.until_hint(other, CALL, 's64', time.perf_counter())
            before = settle(editor)[0]
            idle = editor.client.rss_mib() or 0.0

            count, typed = typing(editor, doc, keys, times)
            during = count - before
            edits(editor, doc, other, rounds, times)
            settle(editor)
            first = editor.request('jai/stats', None)[1]['steps']
            navigation(editor, doc, rounds, times, asked)
            last = editor.request('jai/stats', None)[1]['steps']
            steps = {name: {'count': step['count'] - first.get(name, {}).get('count', 0),
                            'total': step['totalMs'] - first.get(name, {}).get('totalMs', 0.0),
                            'max': step['maxMs']} for name, step in last.items()}
        finally:
            peak = client.finish(True)

    return {'lines': program.lines, 'compiles': during, 'idle': idle, 'typing': typed, 'peak': peak or 0.0,
            'times': times, 'steps': steps, 'asked': asked}


def typing(editor: Editor, doc: Path, keys: int, times: dict) -> int:
    """Types a digit into a body and takes it out again, `keys` keystrokes in all, asking after each what an editor
    asks; the compile count after, and the most memory the server held while typing (MiB)."""
    lines = editor.texts[doc].split('\n')
    row = next(i for i in range(len(lines) // 2, len(lines)) if lines[i] == BODY_LINE)
    cursor = {'line': row, 'character': BODY_LINE.index('0')}
    uri = {'uri': file_uri(doc)}
    visible = {'start': {'line': max(row - 40, 0), 'character': 0}, 'end': {'line': row + 40, 'character': 0}}
    name = {'line': row + 1, 'character': 6}
    asks = {
        'keystroke hints': ('textDocument/inlayHint', {'textDocument': uri, 'range': visible}),
        'keystroke tokens': ('textDocument/semanticTokens/range', {'textDocument': uri, 'range': visible}),
        'keystroke folding': ('textDocument/foldingRange', {'textDocument': uri}),
        'keystroke symbols': ('textDocument/documentSymbol', {'textDocument': uri}),
        'keystroke actions': ('textDocument/codeAction', {
            'textDocument': uri, 'range': {'start': cursor, 'end': cursor}, 'context': {'diagnostics': []}}),
        'keystroke highlight': ('textDocument/documentHighlight', {'textDocument': uri, 'position': cursor}),
        'keystroke hover': ('textDocument/hover', {'textDocument': uri, 'position': name}),
        'keystroke definition': ('textDocument/definition', {'textDocument': uri, 'position': name}),
    }
    most = 0.0
    column = cursor['character']
    for key in range(keys):
        typed = key % 2 == 0
        lines[row] = lines[row][:column] + ('1' if typed else '') + lines[row][column + (0 if typed else 1):]
        edit = insert_edit(row, column, '1') if typed else replace_edit(row, column, row, column + 1, '')
        editor.change(doc, edit, '\n'.join(lines))
        for action, (method, params) in asks.items():
            times[action].append(editor.request(method, params)[0])
        most = max(most, editor.client.rss_mib() or 0.0)
    return compiles(editor), most


def has(code: str | None, name: str):
    """Whether published diagnostics hold one with `code` (any, for `None`) whose message names `name`."""
    return lambda diagnostics: any(code in (None, d.get('code')) and f'`{name}`' in d.get('message', '')
                                   for d in diagnostics)


def gone(lint):
    """Whether published diagnostics hold lints, but none `lint` finds: a report of the edited text's lints, not one
    published before they were found again."""
    return lambda diagnostics: not lint(diagnostics) and any(d.get('source') == 'jailint' for d in diagnostics)


def edits(editor: Editor, doc: Path, other: Path | None, rounds: int, times: dict) -> None:
    """Changes a local's type in a body (adding or removing a lint), writes an unknown name and then a half-written
    statement into the body and takes each out, and changes the probe's result type, each until what the editor shows is current, and saves."""
    for r in range(rounds):
        (old, value), (new, changed) = (('s64', '1'), ('float', '1.5'))[::1 if r % 2 == 0 else -1]
        lint = has('self_assignment', 'editor_local')
        before, after = (('', SELF), (SELF, ''))[r % 2]
        since = len(editor.client.notifications)
        start = editor.replace(doc, LOCAL.replace(' 1;', f' {value};') + before,
                               LOCAL.replace(' 1;', f' {changed};') + after)
        shown = editor.until_hint(doc, 'editor_local :=', new, start)
        linted = editor.until_diagnostics(doc, lint if after else gone(lint), start, since)
        times['body edit'].append(shown)
        times['body edit lints'].append(linted)
        times['body edit, all current'].append(max(shown, linted))

        local = LOCAL.replace(' 1;', f' {changed};')
        for written in (True, False):
            since = len(editor.client.notifications)
            if written:
                start = editor.replace(doc, local, local.replace(f' {changed};', f' {MISSING};'))
            else:
                start = editor.replace(doc, local.replace(f' {changed};', f' {MISSING};'), local)
            error = has(None, MISSING)
            times['body edit errors'].append(
                editor.until_diagnostics(doc, error if written else lambda d: not error(d), start, since))

        text = editor.texts[doc]
        line = text[:text.index(local)].count('\n') + 1

        def broken(d):
            return any(e.get('severity') == 1 and e['range']['start']['line'] == line for e in d)

        for written in (True, False):
            since = len(editor.client.notifications)
            start = editor.replace(doc, *((local, local + HALF) if written else (local + HALF, local)))
            times['body syntax error'].append(
                editor.until_diagnostics(doc, broken if written else lambda d: not broken(d), start, since))

        start = editor.replace(doc, f'-> {old} {{ return {value}; }}', f'-> {new} {{ return {changed}; }}')
        same = editor.until_hint(doc, 'editor_call :=', new, start)
        times['signature edit'].append(same)
        if other:
            elsewhere = editor.until_hint(other, 'editor_call :=', new, start)
            times['signature edit, other file'].append(elsewhere)
            times['signature edit, all current'].append(max(same, elsewhere))

        doc.write_text(editor.texts[doc], encoding='utf-8')
        editor.client.notify('textDocument/didSave', {'textDocument': {'uri': file_uri(doc)}})
        text = editor.texts[doc]
        line, column = position(text, text.index('editor_result()'))
        ms, result = editor.request('textDocument/hover', {
            'textDocument': {'uri': file_uri(doc)}, 'position': {'line': line, 'character': column + 2}})
        if not result:
            raise RuntimeError('save hover: no answer')
        times['save hover'].append(ms)


def navigation(editor: Editor, doc: Path, rounds: int, times: dict, asked: dict) -> None:
    """What a reader of the code asks for, each `rounds` times; each must answer. `asked` gets, per action, the
    programs compiled and bodies replaced by all its requests: a question changes no text, so both must be 0."""
    picks = pick_positions(editor.texts[doc])
    uri = {'uri': file_uri(doc)}
    declaration = picks['declaration']
    at = lambda place, **extra: {  # noqa: E731
        'textDocument': uri, 'position': {'line': place['line'], 'character': place['character']}, **extra}
    asks = {
        'hover': ('textDocument/hover', at(picks['hover'])),
        'definition': ('textDocument/definition', at(picks['hover'])),
        'references': ('textDocument/references', at(declaration, context={'includeDeclaration': True})),
        'highlight': ('textDocument/documentHighlight', at(picks['hover'])),
        'prepare rename': ('textDocument/prepareRename', at(declaration)),
        'rename': ('textDocument/rename', at(declaration, newName=declaration['name'] + '_renamed')),
        'workspace symbols': ('workspace/symbol', {'query': declaration['name'][:6]}),
    }
    if picks['call']:
        asks['signature help'] = ('textDocument/signatureHelp', at(picks['call'], context={
            'triggerKind': 2, 'triggerCharacter': '(', 'isRetrigger': False}))
    if picks['member']:
        asks['completion member'] = ('textDocument/completion', at(picks['member'], context={
            'triggerKind': 2, 'triggerCharacter': '.'}))

    for _ in range(rounds):
        for action, (method, params) in asks.items():
            before = work(editor)
            ms, result = editor.request(method, params)
            # A fast empty answer is not an answer.
            if not result:
                raise RuntimeError(f'{action}: no answer')
            times[action].append(ms)
            after = work(editor)
            seen = asked.get(action, (0, 0))
            asked[action] = (seen[0] + after[0] - before[0], seen[1] + after[1] - before[1])

        # A name typed in a body, then taken out again.
        line, indent, prefix = picks['insert_line'], picks['indent'], picks['hover']['name'][:3]
        text = editor.texts[doc]
        at_line = len('\n'.join(text.split('\n')[:line])) + 1
        editor.change(doc, insert_edit(line, 0, f'{indent}{prefix}\n'),
                      text[:at_line] + f'{indent}{prefix}\n' + text[at_line:])
        times['completion name'].append(editor.request('textDocument/completion', at(
            {'line': line, 'character': len(indent) + len(prefix)}, context={'triggerKind': 1}))[0])
        editor.change(doc, replace_edit(line, 0, line + 1, 0, ''), text)
        # Those edits are replaced in the background, behind lints and publishes that take longer on a slow
        # machine: the next round's first request must not be charged with them.
        settle(editor, steady=2)


def percentile(samples: list[float], fraction: float) -> float:
    ordered = sorted(samples)
    return ordered[min(len(ordered) - 1, int(len(ordered) * fraction))]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    parser.add_argument('workspaces', nargs='+', metavar='LINES[xFILES]',
                        help='generated programs to work in: total lines, and the files they are split over')
    parser.add_argument('--server', required=True, help='the jailsp executable')
    parser.add_argument('--keys', type=int, default=20, help='keystrokes typed in a body (default: %(default)s)')
    parser.add_argument('--rounds', type=int, default=6, help='times each other action is timed (default: %(default)s)')
    parser.add_argument('--mib-per-kloc', type=float, default=0,
                        help='fail when peak memory passes this many MiB per thousand lines, over --base-mib')
    parser.add_argument('--base-mib', type=float, default=0, help='memory allowed before --mib-per-kloc')
    parser.add_argument('--markdown', type=Path, help='also write the tables to this file')
    parser.add_argument('--timeout', type=float, default=600, help='seconds to wait for one answer')
    args = parser.parse_args()
    failed = []
    report = []

    for spec in args.workspaces:
        result = run(str(Path(args.server).resolve()), spec, args.keys, args.rounds, args.timeout)
        first = len(report)
        report += [f'### {spec} lines: {result["compiles"]} compiles while typing; {result["idle"]:.0f} MiB idle, '
                   f'{result["typing"]:.0f} MiB while typing, peak {result["peak"]:.0f} MiB', '',
                   '| action | p50 ms | p95 ms | p99 ms | max ms | programs compiled | bodies replaced |',
                   '|---|---:|---:|---:|---:|---:|---:|']
        for action, samples in result['times'].items():
            if not samples:
                continue
            p95 = percentile(samples, 0.95)
            counts = result['asked'].get(action)
            report.append(f'| {action} | {statistics.median(samples):.1f} | {p95:.1f} | '
                          f'{percentile(samples, 0.99):.1f} | {max(samples):.1f} | '
                          f'{counts[0] if counts else ""} | {counts[1] if counts else ""} |')
            if counts and any(counts):
                failed.append(f'{spec}: {action} compiled {counts[0]} programs and replaced {counts[1]} bodies '
                              f'while it only asked')
        report.append('')
        ranked = sorted(result['steps'].items(), key=lambda item: -item[1]['total'])
        busiest = ranked[:12] + [item for item in ranked[12:] if item[0].startswith(('input waited', 'textDocument/completion', 'publish /'))]
        report += ['Server steps while the navigation actions ran (`jai/stats`, the max is over the whole session):', '',
                   '| step | count | total ms | max ms |', '|---|---:|---:|---:|']
        report += [f'| {name} | {step["count"]} | {step["total"]:.1f} | {step["max"]:.1f} |'
                   for name, step in busiest if step['count']]
        report.append('')
        if result['compiles']:
            failed.append(f'{spec}: typing in a body compiled the program {result["compiles"]} times')
        budget = args.base_mib + args.mib_per_kloc * result['lines'] / 1000
        if args.mib_per_kloc and result['peak'] > budget:
            failed.append(f'{spec}: peak memory {result["peak"]:.0f} MiB is over the budget of {budget:.0f} MiB')
        print('\n'.join(report[first:]), flush=True)

    if args.markdown:
        args.markdown.write_text('\n'.join(report) + '\n', encoding='utf-8')
    for failure in failed:
        print(failure, file=sys.stderr)
    return 1 if failed else 0


if __name__ == '__main__':
    sys.exit(main())
