// Bracket matching in the book's and the playground's editors
// (crates/jacket/src/doc/site/assets/brackets.mjs).
import test from 'node:test';
import assert from 'node:assert/strict';
import { bracketPairs, matchBracket } from '../../crates/jacket/src/doc/site/assets/brackets.mjs';

/** The caret at the `|` of `marked`, and the text without it. */
function caret(marked: string): [string, number] {
  const at = marked.indexOf('|');
  return [marked.slice(0, at) + marked.slice(at + 1), at];
}

/** What `matchBracket` boxes with the caret at the `|`, as the two characters' offsets. */
function boxed(marked: string) {
  const [text, at] = caret(marked);
  return matchBracket(text, at);
}

test('a bracket just before or just after the caret is boxed with its partner', () => {
  assert.deepEqual(boxed('f(|a[1]);'), [1, 6]);
  assert.deepEqual(boxed('f|(a[1]);'), [1, 6]);
  assert.deepEqual(boxed('f(a[1])|;'), [6, 1]);
  assert.deepEqual(boxed('f(a|[1]);'), [3, 5]);
  assert.deepEqual(boxed('main :: () {\n    x := 1;\n}|'), [25, 11]);
});

test('the bracket before the caret wins over the one after it', () => {
  assert.deepEqual(boxed('(a)|[b]'), [2, 0]);
  assert.deepEqual(boxed('((|))'), [1, 2]);
});

test('a caret beside no bracket boxes nothing', () => {
  assert.equal(boxed('f(a, |b);'), null);
  assert.equal(boxed('|'), null);
});

test('brackets in strings and comments do not count', () => {
  assert.equal(boxed('s := "(|";'), null);
  assert.equal(boxed('// (|\nx := 1;'), null);
  assert.equal(boxed('/* ( /* nested ) */ (| */ x;'), null);
  assert.deepEqual(boxed('f(|"):", /* ) */ 1);'), [1, 17]);
  assert.deepEqual(boxed('s := "a \\" )";\ng(|)'), [16, 17]);
});

test('brackets in a here-string do not count, and code after its end does', () => {
  const text = 'f(#string END\n  ) ( }\n  END, x)|;';
  assert.deepEqual(boxed(text), [text.indexOf('x)') + 1, 1]);
  assert.equal(boxed('#string,cr END\n(|\nEND'), null);
});

test('an unmatched bracket or one of the wrong kind boxes nothing', () => {
  assert.equal(boxed('f(|a;'), null);
  assert.equal(boxed('a]|;'), null);
  assert.deepEqual(boxed('(a])|'), [3, 0]);
  // The unmatched `]` before the caret gives way to the `)` after it.
  assert.deepEqual(boxed('(a]|)'), [3, 0]);
  assert.deepEqual(
    bracketPairs('(]'),
    new Map([
      [0, -1],
      [1, -1],
    ]),
  );
});
