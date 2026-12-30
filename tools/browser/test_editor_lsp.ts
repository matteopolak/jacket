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
  messageLines,
  placeTip,
  pointAt,
  problemsAt,
  problemsOf,
  renderTip,
  rolesOf,
} from '../../crates/jacket/src/doc/site/assets/editor-lsp.mjs';

type Range = {
  start: { line: number; character: number };
  end: { line: number; character: number };
};
type Diagnostic = {
  range: Range;
  severity?: number;
  message: string;
  relatedInformation?: { location: { uri: string; range: Range }; message: string }[];
  data?: unknown;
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
    {
      range: range(2, 20, 24),
      severity: 1,
      message: 'no member `name`',
      relatedInformation: [
        { location: { uri: ROOT + 'main.jai', range: range(6, 17, 43) }, message: 'called here' },
        {
          location: { uri: 'file:///stdlib/modules/Basic/module.jai', range: range(9, 0, 4) },
          message: 'declared here',
        },
      ],
    },
  ];
  for (const d of cases) assert.deepEqual(fromMark('main.jai', compact(d)), fromLsp('main.jai', d));
  assert.deepEqual(compact(cases[0]), [2, 13, 2, 17, 1, 'type mismatch: expected `s64`']);
  // Notes travel with their message; a note outside the editors' files keeps its file's name.
  assert.deepEqual(compact(cases[4]).at(6), [
    [6, 17, 6, 43, 'called here', 'main.jai'],
    [9, 0, 9, 4, 'declared here', 'module.jai'],
  ]);
  const notes = fromLsp('main.jai', cases[4]).notes ?? [];
  assert.deepEqual(
    notes.map((n) => n.at),
    ['main.jai:7:18', 'module.jai:10:1'],
  );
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
  assert.deepEqual(problemsAt([ranged], 'main.jai', lines, 0, 6), [{ d: ranged, part: -1 }]);
  assert.deepEqual(problemsAt([ranged], 'main.jai', lines, 0, 9), []);
  assert.deepEqual(problemsAt([ranged], 'main.jai', lines, 1, 6), []);
  // With no end, the name from where it starts.
  const open = { severity: 'warning', file: 'main.jai', line: 2, column: 6, message: 'no bar' };
  assert.deepEqual(problemsAt([open], 'main.jai', lines, 1, 7), [{ d: open, part: -1 }]);
  assert.deepEqual(problemsAt([open], 'main.jai', lines, 1, 9), []);
});

test("a message is found by pointing at a note's place, and the hint there is not a message", () => {
  const lines = ['x := it.name;', '', 'find(a, "two");'];
  const error: Diagnostic = {
    range: range(0, 8, 12),
    severity: 1,
    message: 'no member `name`',
    relatedInformation: [
      { location: { uri: ROOT + 'main.jai', range: range(2, 0, 14) }, message: 'called here' },
    ],
  };
  const hint: Diagnostic = {
    range: range(2, 0, 14),
    severity: 4,
    message: 'called here\nerror: no member `name`',
    data: { related: true },
  };
  const diags = problemsOf('main.jai', [error, hint]);
  assert.equal(diags.length, 1);
  assert.deepEqual(problemsAt(diags, 'main.jai', lines, 2, 3), [{ d: diags[0], part: 0 }]);
  assert.deepEqual(problemsAt(diags, 'main.jai', lines, 0, 9), [{ d: diags[0], part: -1 }]);
  // Another file's places are not this one's.
  assert.deepEqual(problemsAt(diags, 'other.jai', lines, 2, 3), []);
});

/** Just enough of an element for the popover's layout: tag, class, children and text. */
class Node {
  tagName: string;
  className = '';
  children: (Node | string)[] = [];
  innerHTML = '';
  title = '';
  type = '';
  attributes: Record<string, string> = {};
  listeners: Record<string, () => void> = {};
  classList = {
    add: (name: string) => {
      this.className = `${this.className} ${name}`.trim();
    },
  };
  constructor(tag: string) {
    this.tagName = tag;
  }
  setAttribute(name: string, value: string) {
    this.attributes[name] = value;
  }
  addEventListener(event: string, listener: () => void) {
    this.listeners[event] = listener;
  }
  /** The elements below this one whose class list has `name`, in order. */
  all(name: string): Node[] {
    return this.children.flatMap((c) =>
      typeof c === 'string'
        ? []
        : [...(c.className.split(' ').includes(name) ? [c] : []), ...c.all(name)],
    );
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

test('a message with a help line shows its severity in colour and its lines as text', () => {
  withPage({}, () => {
    const tip = new Node('div');
    const d = fromLsp('main.jai', {
      range: range(0, 0, 7),
      severity: 2,
      message: '`3.14159` is an approximation of `PI`\nhelp: write `PI` from `Math`',
    });
    renderTip(tip as any, '', (code) => code, [{ d, part: -1 }]);
    assert.equal(tip.children.length, 1);
    const box = tip.children[0] as Node;
    assert.equal(box.className, 'dg-pb');
    // Only the severity carries its colour's class; the text is the popover's own colour.
    assert.deepEqual(
      box.all('warning').map((n) => n.className),
      ['dg-sev warning'],
    );
    assert.match(box.textContent, /^warning 3\.14159 is an approximation of PI/);
    assert.equal(box.all('dg-label')[0].textContent, 'help:');
    assert.match(box.all('dg-pb-line')[0].textContent, /write PI from Math/);
    // No places to list for a message without notes.
    assert.deepEqual(box.all('dg-parts'), []);
    assert.doesNotMatch(tip.textContent, /null/);
  });
});

test('the lines after a message are its notes and help, each its own row, with blank ones left out', () => {
  withPage({}, () => {
    const lines = messageLines(
      ['help: a similar name exists: `print`', '  ', '  remove it'],
      (code) => code,
    ) as unknown as Node[];
    assert.deepEqual(
      lines.map((l) => l.textContent),
      ['help: a similar name exists: print', 'remove it'],
    );
    assert.equal(lines[0].all('dg-label')[0].textContent, 'help:');
    assert.deepEqual(lines[1].all('dg-label'), []);
  });
});

test('a message with notes lists its places, marks the pointed one and links the ones the editor shows', () => {
  withPage({}, () => {
    const d = fromLsp('main.jai', {
      range: range(2, 20, 24),
      severity: 1,
      message: 'no member `name`\nnote: `s64` has no members',
      relatedInformation: [
        { location: { uri: ROOT + 'main.jai', range: range(6, 17, 43) }, message: 'called here' },
        {
          location: { uri: 'file:///stdlib/Basic.jai', range: range(9, 0, 4) },
          message: 'declared here',
        },
      ],
    });
    const went: string[] = [];
    const go = {
      can: (p: { file: string }) => p.file === 'main.jai',
      to: (p: { file: string; line: number; column: number }) =>
        went.push(`${p.file}:${p.line}:${p.column}`),
    };
    // The same message whichever part is pointed at; only the mark moves.
    for (const part of [-1, 0]) {
      const tip = new Node('div');
      renderTip(tip as any, 'x: int', (code) => code, [{ d, part }], go);
      assert.deepEqual(
        tip.children.map((c) => (c as Node).className),
        ['dg-pb', 'dg-s'],
      );
      const rows = tip.all('dg-part');
      assert.deepEqual(
        rows.map((r) => r.all('dg-at')[0].textContent),
        ['main.jai:3:21', 'main.jai:7:18', 'Basic.jai:10:1'],
      );
      assert.deepEqual(
        rows.map((r) => r.className),
        rows.map((_, n) => (n - 1 === part ? 'dg-part here' : 'dg-part')),
      );
      assert.equal(rows[part + 1].attributes['aria-current'], 'location');
      assert.match(rows[1].textContent, /called here/);
      // The library file is not in the editor: its place is text, not a button.
      assert.deepEqual(
        rows.map((r) => r.all('dg-at')[0].tagName),
        ['button', 'button', 'span'],
      );
      rows[1].all('dg-at')[0].listeners.click();
    }
    assert.deepEqual(went, ['main.jai:7:18', 'main.jai:7:18']);
  });
});

/**
 * `pointAt` over a page whose code layout (`window.jacketLayout` of site.js) finds the character
 * at offset `x` under any point, or none at -1: an inlay hint or a point off the text.
 */
function pointing(text: string, x: number) {
  const g = globalThis as any;
  const saved = g.window;
  g.window = { jacketLayout: { char: (_pre: unknown, at: number) => at } };
  try {
    return pointAt({} as any, text, x, 0);
  } finally {
    g.window = saved;
  }
}

test('pointing at a character gives its row and column, and a name gives its span', () => {
  const text = 'x := price * 100;\ny := x;';
  assert.deepEqual(pointing(text, 5), { row: 0, column: 5, from: 5, to: 10 });
  assert.deepEqual(pointing(text, 10), { row: 0, column: 10, from: 10, to: 11 });
  assert.deepEqual(pointing(text, 23), { row: 1, column: 5, from: 5, to: 6 });
});

test('pointing off the text, at an inlay hint or at the end of a line gives nothing', () => {
  const text = 'x := 1;\ny := x;';
  assert.equal(pointing(text, -1), null);
  assert.equal(pointing(text, 7), null);
});

test("the server's token types colour names as the highlighter does", () => {
  assert.deepEqual(
    rolesOf([
      [0, 0, 4, 'function'],
      [0, 8, 1, 'parameter'],
      [1, 4, 2, 'keyword'],
      [2, 0, 3, 'type'],
      [2, 6, 5, 'property'],
      [3, 0, 4, 'enumMember'],
      [3, 6, 4, 'namespace'],
      [4, 0, 6, 'operator'],
    ]),
    [
      [0, 0, 4, 'f'],
      [0, 8, 1, 'v'],
      [2, 0, 3, 't'],
      [2, 6, 5, 'p'],
      [3, 0, 4, 'e'],
      [3, 6, 4, 'm'],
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

test('a popover is placed inside its bounds at every edge', () => {
  const bounds = { left: 0, top: 0, right: 400, bottom: 300 };
  const inside = (p: { left: number; top: number; maxHeight: number }, w: number, h: number) => {
    const height = Math.min(h, p.maxHeight);
    assert(p.left >= bounds.left && p.left + w <= bounds.right, `left ${p.left}`);
    assert(p.top >= bounds.top && p.top + height <= bounds.bottom, `top ${p.top} height ${height}`);
  };
  const size = { width: 200, height: 120 };
  // Room above: it sits above the pointer.
  const mid = placeTip({ x: 100, y: 200 }, size, bounds);
  assert(mid.top + size.height <= 200);
  inside(mid, size.width, size.height);
  // Near the top, it goes below.
  const top = placeTip({ x: 100, y: 20 }, size, bounds);
  assert(top.top > 20);
  inside(top, size.width, size.height);
  // At the right and left edges it is moved in.
  inside(placeTip({ x: 395, y: 200 }, size, bounds), size.width, size.height);
  inside(placeTip({ x: -5, y: 200 }, size, bounds), size.width, size.height);
  // Too tall for either side: it takes the larger side and is cut to fit.
  const tall = { width: 200, height: 500 };
  const cut = placeTip({ x: 100, y: 120 }, tall, bounds);
  assert(cut.maxHeight < tall.height);
  inside(cut, tall.width, tall.height);
  // Wider than the bounds: it starts at the left margin.
  const wide = placeTip({ x: 100, y: 200 }, { width: 600, height: 50 }, bounds);
  assert.equal(wide.left, 8);
});
