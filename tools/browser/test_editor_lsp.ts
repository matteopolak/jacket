// What the playground and the docs' editors share of the language server
// (crates/jacket/src/doc/site/assets/editor-lsp.mjs). `jacket doc` runs the same file to find the
// messages a page carries, so a page's messages must read back as the server's own.
import test from 'node:test';
import assert from 'node:assert/strict';
import {
  ROOT,
  compact,
  createServer,
  flagged,
  fromLsp,
  fromMark,
  marksOf,
  messagesAt,
} from '../../crates/jacket/src/doc/site/assets/editor-lsp.mjs';

type Diagnostic = {
  range: { start: { line: number; character: number }; end: { line: number; character: number } };
  severity?: number;
  message: string;
};

type LspMessage = { id?: number; method?: string; result?: any; params?: any };

const range = (line: number, from: number, to: number, endLine = line) => ({
  start: { line, character: from },
  end: { line: endLine, character: to },
});

/** A server that reports an error on `bad` in a program, and records what it was sent. */
function fake() {
  const sent: LspMessage[] = [];
  const send = async (messages: Record<string, any>[]): Promise<LspMessage[]> => {
    sent.push(...messages);
    return messages.flatMap((m): LspMessage[] => {
      if (m.method === 'initialize') return [{ id: m.id, result: { capabilities: {} } }];
      if (m.method !== 'textDocument/didOpen' && m.method !== 'textDocument/didChange') return [];
      const doc = m.params.textDocument;
      const text: string = doc.text ?? m.params.contentChanges[0].text;
      const at = text.indexOf('bad');
      const diagnostics: Diagnostic[] =
        at < 0 ? [] : [{ range: range(0, at, at + 3), severity: 1, message: 'bad: no' }];
      return [
        {
          method: 'textDocument/publishDiagnostics',
          params: { uri: doc.uri, version: doc.version, diagnostics },
        },
      ];
    });
  };
  return { sent, server: createServer(send) };
}

test('a mark reads back as the message the server gave', () => {
  const cases: Diagnostic[] = [
    { range: range(2, 13, 17), severity: 1, message: 'type mismatch: expected `s64`' },
    { range: range(0, 0, 15), severity: 2, message: 'unused import "Basic"\nremove it' },
    { range: range(4, 3, 9, 6), severity: 4, message: 'a hint over two lines' },
    { range: range(1, 1, 1), message: 'no severity means error' },
  ];
  for (const d of cases) assert.deepEqual(fromMark('main.jai', compact(d)), fromLsp('main.jai', d));
  assert.deepEqual(compact(cases[0]), [2, 13, 2, 17, 1, 'type mismatch: expected `s64`']);
  assert.equal(fromLsp('main.jai', cases[3]).severity, 'error');
  assert.equal(fromLsp('main.jai', cases[2]).severity, 'hint');
});

test('the server is started once and told only what changed', async () => {
  const { sent, server } = fake();
  assert.equal(server.ready, false);
  await server.sync({ 'main.jai': 'one' });
  assert.equal(server.ready, true);
  assert.deepEqual(
    sent.map((m) => m.method),
    ['initialize', 'initialized', 'textDocument/didOpen'],
  );
  sent.length = 0;
  assert.deepEqual(await server.sync({ 'main.jai': 'one' }), []);
  assert.equal(sent.length, 0);
  await server.sync({ 'main.jai': 'two' });
  assert.deepEqual(
    sent.map((m) => [m.method, m.params.textDocument.version]),
    [['textDocument/didChange', 2]],
  );
  assert.equal(server.has('main.jai', 'two'), true);
  assert.equal(server.has('main.jai', 'one'), false);
  sent.length = 0;
  await server.sync({});
  assert.deepEqual(
    sent.map((m) => m.method),
    ['textDocument/didClose'],
  );
});

test('a reset server starts again', async () => {
  const { sent, server } = fake();
  await server.sync({ 'main.jai': 'one' });
  server.reset();
  assert.equal(server.ready, false);
  sent.length = 0;
  await server.sync({ 'main.jai': 'one' });
  assert.deepEqual(
    sent.map((m) => m.method),
    ['initialize', 'initialized', 'textDocument/didOpen'],
  );
});

test('only messages about the text the server has now are taken', async () => {
  const { server } = fake();
  await server.sync({ 'main.jai': 'bad' });
  const late = {
    method: 'textDocument/publishDiagnostics',
    params: { uri: ROOT + 'main.jai', version: 0, diagnostics: [] },
  };
  const other = {
    method: 'textDocument/publishDiagnostics',
    params: { uri: 'file:///elsewhere/a.jai', version: 1, diagnostics: [] },
  };
  assert.deepEqual(server.published([late, other]), {});
});

test('what a page carries is what a server started on the same text says', async () => {
  const built = fake().server;
  const first = await marksOf(built, 'x := bad;');
  assert.deepEqual(first, [[0, 5, 0, 8, 1, 'bad: no']]);
  // A reader's server opens the text; the page's messages are the same ones.
  const live = fake().server;
  const found = live.published(await live.sync({ 'main.jai': 'x := bad;' }))['main.jai'];
  assert.deepEqual(
    first.map((m) => fromMark('main.jai', m)),
    found.map((d) => fromLsp('main.jai', d)),
  );
  // The next program on the same server is a change of the file, and still gets its messages.
  assert.deepEqual(await marksOf(built, 'fine'), []);
  assert.deepEqual(await marksOf(built, 'bad'), [[0, 0, 0, 3, 1, 'bad: no']]);
});

test('a line shows its most serious message, and a hint shows none', () => {
  const diags = [
    { severity: 'warning', file: 'main.jai', line: 3, column: 1, message: 'w' },
    { severity: 'error', file: 'main.jai', line: 3, column: 5, message: 'e' },
    { severity: 'hint', file: 'main.jai', line: 4, column: 1, message: 'h' },
    { severity: 'information', file: 'main.jai', line: 6, column: 1, message: 'i' },
    { severity: 'error', file: 'other.jai', line: 1, column: 1, message: 'x' },
  ];
  assert.deepEqual(
    [...flagged(diags, 'main.jai')],
    [
      [3, 'error'],
      [6, 'information'],
    ],
  );
});

test('a message is found by pointing at its range, or at the name it starts', () => {
  const lines = ['x := foo + 1;', 'y := bar;'];
  const ranged = fromLsp('main.jai', { range: range(0, 5, 8), severity: 1, message: 'no foo' });
  assert.deepEqual(messagesAt([ranged], 'main.jai', lines, 0, 6), ['error: no foo']);
  assert.deepEqual(messagesAt([ranged], 'main.jai', lines, 0, 9), []);
  assert.deepEqual(messagesAt([ranged], 'main.jai', lines, 1, 6), []);
  // With no end, the name from where it starts.
  const open = { severity: 'warning', file: 'main.jai', line: 2, column: 6, message: 'no bar' };
  assert.deepEqual(messagesAt([open], 'main.jai', lines, 1, 7), ['warning: no bar']);
  assert.deepEqual(messagesAt([open], 'main.jai', lines, 1, 9), []);
});
