// The editors of the docs (crates/jacket/src/doc/site/assets/site.js and playground.js): what an
// example shows as built, which decides whether the reader has edited it and so whether the
// language server runs, how the code under an editor's textarea follows its scroll, and what an
// edit keeps of the server's inlay hints.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';
import vm from 'node:vm';

const assets = new URL('../../crates/jacket/src/doc/site/assets/', import.meta.url);
const site = await readFile(new URL('site.js', assets), 'utf8');
const playground = await readFile(new URL('playground.js', assets), 'utf8');

/** The text of a script from `from` up to the next `to`. */
function piece(from: string, to: string, script = site) {
  const start = script.indexOf(from);
  const end = script.indexOf(to, start + from.length);
  assert(start >= 0 && end > start, `the script has ${from.trim()}`);
  return script.slice(start, end);
}

/** A line span of a block showing part of a program. */
const span = (text: string, hidden: boolean) => ({
  textContent: text,
  hasAttribute: (name: string) => name === 'hidden' && hidden,
});

/** A figure whose code shows `text`, or for part of a program, holds `lines`. */
function figure(text: string, lines: ReturnType<typeof span>[] = []) {
  const pre = { textContent: text };
  return {
    pre,
    querySelector: (selector: string) => (selector === 'pre.code' ? pre : null),
    querySelectorAll: () => Object.assign([...lines], { forEach: lines.forEach.bind(lines) }),
  };
}

/** `shownText` of site.js over `figures`, each read once before `edit` and once after. */
function shown(figures: ReturnType<typeof figure>[], edit: () => void) {
  const context = { figures, edit, before: [] as string[], after: [] as string[] };
  vm.runInNewContext(
    `var windows = new WeakMap();\n${piece('  function windowOf(', '  /**\n   * The text around')}\n` +
      'before = figures.map(shownText); edit(); after = figures.map(shownText);',
    context,
  );
  return context;
}

test('an example keeps the text it was built with after a reader edits it', () => {
  const whole = figure('main :: () {\n    print("hi");\n}');
  const part = figure('', [
    span('a :: 1;\n', true),
    span('b :: 2;\n', false),
    span('c :: 3;', true),
  ]);
  const { before, after } = shown([whole, part], () => {
    // An edit puts the reader's text in the code the page shows.
    whole.pre.textContent = 'main :: () {\n    print("hi");\n    x: int = "oops";\n}';
    part.pre.textContent = 'b :: 4;';
  });

  assert.deepEqual(before, ['main :: () {\n    print("hi");\n}', 'b :: 2;']);
  assert.deepEqual(after, before);
});

/** A scrollable element; `k` is the `--k` it inherits. */
function scroller(top = 0, left = 0, k = '') {
  return { scrollTop: top, scrollLeft: left, k, style: { transform: '' } };
}

/**
 * Scrolls a textarea to `top` and `left` under `--k` (none on a desktop) and runs the playground's
 * scroll handling, with site.js's `followScroll` as `window.jacketFollow`.
 */
function playgroundScrolled(top: number, left: number, k: string) {
  const context = {
    area: scroller(top, left, k),
    pre: scroller(),
    gutter: scroller(),
    marksIn: scroller(),
    getComputedStyle: (e: { k: string }) => ({ getPropertyValue: () => e.k }),
    window: {} as Record<string, unknown>,
  };
  vm.runInNewContext(
    `${piece('  function followScroll(', '  window.jacketFollow')}\n` +
      'window.jacketFollow = followScroll;\n' +
      `${piece('  function follow() {', '\n  }\n', playground)}\n  }\nfollow();`,
    context,
  );
  return context;
}

test('the playground scrolls its code, line numbers and underlines with the textarea', () => {
  const { pre, gutter, marksIn } = playgroundScrolled(300, 40, '');
  assert.deepEqual([pre.scrollTop, pre.scrollLeft, gutter.scrollTop], [300, 40, 300]);
  assert.equal(marksIn.style.transform, 'translate(-40px, -300px)');
});

test('on a phone the drawn code scrolls by the scaled textarea scroll', () => {
  // The textarea is 16px drawn at 14px, so 320 of its pixels are 280 of the code's.
  const { pre, gutter, marksIn } = playgroundScrolled(320, 80, '0.875');
  assert.deepEqual([pre.scrollTop, pre.scrollLeft, gutter.scrollTop], [280, 70, 280]);
  assert.equal(marksIn.style.transform, 'translate(-70px, -280px)');
});

/** `carried` of site.js: the hints at `keys` of `before`, carried over an edit to `after`. */
function carried(before: string, after: string, keys: string[]) {
  const context = {
    was: { text: before, roles: new Map(), hints: new Map(keys.map((k) => [k, k])) },
    after,
    out: null as null | { hints: Map<string, string> },
  };
  vm.runInNewContext(
    `${piece('  function lineOf(', '  function runtimeUrls(')}\nout = carried(was, after);`,
    context,
  );
  return [...(context.out?.hints.keys() ?? [])];
}

test('an edit keeps the hints of the lines it leaves alone and drops those of the lines it touches', () => {
  const text = 'a := 1;\nfor xs b();\nc := 2;';
  // A line typed above moves the hints below it down a line.
  assert.deepEqual(carried(text, 'new;\n' + text, ['1:4', '2:1']), ['2:4', '3:1']);
  // Typing in a line drops its hints and leaves the others where they are.
  assert.deepEqual(carried(text, text.replace('b()', 'bb()'), ['0:1', '1:4', '2:1']), [
    '0:1',
    '2:1',
  ]);
  // Joining two lines drops the hints of both and moves those below up.
  assert.deepEqual(carried(text, text.replace(';\nfor', '; for'), ['0:1', '1:4', '2:1']), [
    '1:1',
  ]);
});
