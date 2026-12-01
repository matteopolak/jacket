// The editors of the docs (crates/jacket/src/doc/site/assets/site.js): what an example shows as
// built, which decides whether the reader has edited it and so whether the language server runs.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';
import vm from 'node:vm';

const site = await readFile(
  new URL('../../crates/jacket/src/doc/site/assets/site.js', import.meta.url),
  'utf8',
);

/** The text of site.js from `from` up to the next `to`. */
function piece(from: string, to: string) {
  const start = site.indexOf(from);
  const end = site.indexOf(to, start + from.length);
  assert(start >= 0 && end > start, `site.js has ${from.trim()}`);
  return site.slice(start, end);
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
