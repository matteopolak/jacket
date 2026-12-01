// What the playground and the docs' editors share of the language server
// (crates/jacket/src/doc/site/assets/editor-lsp.mjs). `jacket doc` runs the same file to find the
// messages a page carries, so a page's messages must read back as the server's own.
import test from 'node:test';
import assert from 'node:assert/strict';
import {
  HOVER,
  ROOT,
  compact,
  createServer,
  flagged,
  fromLsp,
  fromMark,
  hoverTip,
  marksOf,
  messagesAt,
  pointAt,
  renderTip,
  rolesOf,
  shifted,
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

/** Just enough of an element for the popover's layout: tag, class, children and text. */
class Node {
  tagName: string;
  className = '';
  children: (Node | string)[] = [];
  innerHTML = '';
  constructor(tag: string) {
    this.tagName = tag;
  }
  set textContent(text: string) {
    this.children = text ? [text] : [];
  }
  get textContent(): string {
    return this.children
      .map((c) => (typeof c === 'string' ? c : c.textContent || c.innerHTML))
      .join('');
  }
  append(...items: (Node | string | null)[]) {
    // As in a page, `append(null)` adds the text "null".
    for (const item of items) this.children.push(item instanceof Node ? item : String(item));
  }
}

/** Runs `body` with `document` and `getComputedStyle` standing in for a page's. */
function withPage<T>(style: Record<string, string>, body: () => T): T {
  const g = globalThis as any;
  const saved = { document: g.document, getComputedStyle: g.getComputedStyle };
  g.document = {
    createElement: (tag: string) => (tag === 'canvas' ? { getContext: () => null } : new Node(tag)),
  };
  g.getComputedStyle = () => style;
  try {
    return body();
  } finally {
    Object.assign(g, saved);
  }
}

test('a message with a help line shows both lines in its note', () => {
  withPage({}, () => {
    const tip = new Node('div');
    const text = 'warning: `3.14159` is an approximation of `PI`\nwrite `PI` from `Math`';
    renderTip(tip as any, text, (code) => code);
    assert.equal(tip.children.length, 1);
    const note = tip.children[0] as Node;
    assert.equal(note.className, 'dg-tip-note warning');
    assert.match(note.textContent, /approximation of PI.*write PI from Math/s);
    assert.doesNotMatch(tip.textContent, /null/);
  });
});

test("a note then the server's types lay out as a note and a section", () => {
  withPage({}, () => {
    const tip = new Node('div');
    renderTip(tip as any, 'error: no foo\nhelp: write bar\n\nfoo: int\nsome notes', (code) => code);
    assert.deepEqual(
      tip.children.map((c) => (c as Node).className),
      ['dg-tip-note error', 'dg-s'],
    );
    assert.doesNotMatch(tip.textContent, /null/);
  });
});

test('pointing anywhere in a line gives a position, and a name gives its span', () => {
  // 10px cells, no padding: column n spans x in [10n, 10n + 10).
  const style = {
    fontSize: '10px',
    fontFamily: 'mono',
    lineHeight: '20px',
    tabSize: '4',
    paddingLeft: '0',
    paddingTop: '0',
  };
  const box = { getBoundingClientRect: () => ({ left: 0, top: 0 }), scrollLeft: 0, scrollTop: 0 };
  withPage(style, () => {
    const at = (column: number) => pointAt(box as any, 'x := price * 100;', column * 6 + 1, 5);
    assert.deepEqual(at(5), { row: 0, column: 5, from: 5, to: 10 });
    assert.deepEqual(at(10), { row: 0, column: 10, from: 10, to: 11 });
    assert.deepEqual(at(11), { row: 0, column: 11, from: 11, to: 12 });
    assert.equal(pointAt(box as any, 'x := price * 100;', 30 * 6, 5), null);
  });
});

test('an inlay hint pushes the text after it along, and pointing at it gives nothing', () => {
  const style = {
    fontSize: '10px',
    fontFamily: 'mono',
    lineHeight: '20px',
    tabSize: '4',
    paddingLeft: '0',
    paddingTop: '0',
  };
  const box = { getBoundingClientRect: () => ({ left: 0, top: 0 }), scrollLeft: 0, scrollTop: 0 };
  // `x: int := 1;`: the hint `: int` is drawn before index 1 of row 0.
  const hints = new Map([[0, [[1, 5]] as [number, number][]]]);
  assert.equal(shifted(hints, 0, 0, 0), 0);
  assert.equal(shifted(hints, 0, 1, 1), 6);
  assert.equal(shifted(hints, 0, 1, 1, true), 1);
  assert.equal(shifted(hints, 1, 3, 3), 3);
  withPage(style, () => {
    const at = (column: number) => pointAt(box as any, 'x := 1;', column * 6 + 1, 5, hints);
    assert.deepEqual(at(0), { row: 0, column: 0, from: 0, to: 1 });
    assert.equal(at(2), null);
    assert.deepEqual(at(7), { row: 0, column: 2, from: 2, to: 3 });
  });
});

test("the server's token types colour names as the highlighter does", () => {
  assert.deepEqual(
    rolesOf([
      [0, 0, 4, 'function'],
      [0, 8, 1, 'parameter'],
      [1, 4, 2, 'keyword'],
      [2, 0, 3, 'type'],
      [2, 6, 5, 'property'],
    ]),
    [
      [0, 0, 4, 'f'],
      [0, 8, 1, 'v'],
      [2, 0, 3, 't'],
    ],
  );
});

/** A popover element: its `hidden`, its classes and its listeners. */
function tipElement() {
  const listeners: Record<string, () => void> = {};
  const classes = new Set<string>();
  return {
    hidden: true,
    listeners,
    classList: {
      add: (c: string) => classes.add(c),
      remove: (c: string) => classes.delete(c),
      contains: (c: string) => classes.has(c),
    },
    addEventListener: (type: string, f: () => void) => (listeners[type] = f),
  };
}

test('a popover goes soon after the pointer leaves its name, and stays on it or on itself', (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const g = globalThis as any;
  const saved = g.matchMedia;
  g.matchMedia = () => ({ matches: false });
  try {
    const el = tipElement();
    const tip = hoverTip(el as any);
    tip.show('0:4');
    assert.equal(el.hidden, false);
    assert.equal(tip.about, '0:4');

    // On its own name it stays, however long.
    tip.at('0:4');
    t.mock.timers.tick(5000);
    assert.equal(el.hidden, false);

    // Off the name it fades out after HOVER.linger, then is hidden after HOVER.fade.
    tip.at('1:0');
    t.mock.timers.tick(HOVER.linger - 1);
    assert.equal(el.classList.contains('dg-out'), false);
    t.mock.timers.tick(1);
    assert.equal(el.classList.contains('dg-out'), true);
    assert.equal(tip.about, '');
    t.mock.timers.tick(HOVER.fade);
    assert.equal(el.hidden, true);
    assert.equal(el.classList.contains('dg-out'), false);

    // Moving onto the popover keeps it.
    tip.show('2:0');
    tip.leave();
    el.listeners.mouseenter();
    t.mock.timers.tick(5000);
    assert.equal(el.hidden, false);
    el.listeners.mouseleave();
    t.mock.timers.tick(HOVER.linger);
    t.mock.timers.tick(HOVER.fade);
    assert.equal(el.hidden, true);
    assert.ok(HOVER.linger >= 150 && HOVER.linger <= 300);
    assert.ok(HOVER.fade >= 120 && HOVER.fade <= 150);
  } finally {
    g.matchMedia = saved;
  }
});
