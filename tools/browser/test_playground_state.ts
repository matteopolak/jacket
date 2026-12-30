// The playground page's address and option rules (crates/jacket/src/doc/site/assets/playground-state.mjs).
import test from 'node:test';
import assert from 'node:assert/strict';
import {
  DEFAULTS,
  added,
  addProblem,
  decode,
  encode,
  formatConfig,
  fromBase64,
  fromLink,
  isPacked,
  spaceOf,
  exampleSpace,
  holds,
  moved,
  removed,
  removesAll,
  rows,
  toBase64,
  words,
} from '../../crates/jacket/src/doc/site/assets/playground-state.mjs';
import * as coder from '../../crates/jacket/src/doc/site/assets/playground-link.mjs';
import type { Workspace } from '../../crates/jacket/src/doc/site/assets/playground-state.mjs';

const one = { files: { 'main.jai': 'main :: () {}\n' }, active: 'main.jai', example: '' };
const two = {
  files: { 'main.jai': '#load "a.jai";\n', 'a.jai': 'x :: 1;\n' },
  active: 'a.jai',
  example: 'hello',
};

test('code survives the address, including text outside ASCII', () => {
  const text = 'print("héllo ✓ 😀\\n");\n';
  assert.equal(fromBase64(toBase64(text)), text);
  assert.doesNotMatch(toBase64(text), /[+/=]/);
});

test('the code is packed, with no options at their defaults', () => {
  const fragment = encode(one, DEFAULTS, coder);
  assert.match(fragment, /^j1=[\w-]+$/);
  assert.ok(fragment.length < 'code='.length + toBase64('main :: () {}\n').length);
  assert.ok(isPacked('#' + fragment));
  assert.deepEqual(decode('#' + fragment, DEFAULTS, coder), { work: one, options: DEFAULTS });
});

test('without the coder, code is written and read as before, and a packed link is left alone', () => {
  assert.equal(encode(one, DEFAULTS, null), 'code=' + toBase64('main :: () {}\n'));
  assert.match(encode(two, DEFAULTS, null), /^files=[\w-]+&file=a\.jai&example=hello$/);
  assert.equal(decode('#' + encode(one, DEFAULTS, coder), DEFAULTS).work, null);
  assert.ok(!isPacked('#code=bWFpbiA6OiAoKSB7fQo&args=j1=x'));
});

test('the #code= and #files= links from before, and of the docs, still open', () => {
  assert.deepEqual(decode('#code=bWFpbiA6OiAoKSB7fQo', DEFAULTS), { work: one, options: DEFAULTS });
  const files =
    '#files=eyJtYWluLmphaSI6IiNsb2FkIFwiYS5qYWlcIjtcbiIsImEuamFpIjoieCA6OiAxO1xuIn0' +
    '&file=a.jai&example=hello&limit=2b';
  assert.deepEqual(decode(files, DEFAULTS), { work: two, options: { ...DEFAULTS, limit: '2b' } });
});

test('code too large to pack travels as it did before', () => {
  const text = 'x'.repeat(70_000);
  const lone = { ...one, files: { 'main.jai': text } };
  assert.equal(encode(lone, DEFAULTS, coder), 'code=' + toBase64(text));
  assert.deepEqual(decode(encode(lone, DEFAULTS, coder), DEFAULTS).work, lone);
  const more = { ...two, files: { ...two.files, 'b.jai': text } };
  assert.match(encode(more, DEFAULTS, coder), /^files=[\w-]+&file=a\.jai&example=hello$/);
  assert.deepEqual(decode(encode(more, DEFAULTS, coder), DEFAULTS).work, more);
});

test('options that differ travel with the code', () => {
  const options = { ...DEFAULTS, limit: '2b', args: 'a "b c"', show: 'errors', indent: '2' };
  const fragment = encode(one, options, coder);
  assert.match(fragment, /&limit=2b&args=a%20%22b%20c%22&show=errors&indent=2$/);
  assert.doesNotMatch(fragment, /braces|stdin/);
  assert.deepEqual(decode(fragment, DEFAULTS, coder).options, options);
});

test('several files travel together and keep the open one', () => {
  const fragment = encode(two, DEFAULTS, coder);
  assert.match(fragment, /^j1=[\w-]+&example=hello$/);
  assert.deepEqual(decode(fragment, DEFAULTS, coder).work, two);
});

test('a fragment with no code, or broken code, leaves the page alone', () => {
  assert.equal(decode('', DEFAULTS).work, null);
  assert.deepEqual(decode('#limit=20m', DEFAULTS), {
    work: null,
    options: { ...DEFAULTS, limit: '20m' },
  });
  assert.deepEqual(decode('#code=%%%', DEFAULTS), { work: null, options: DEFAULTS });
  for (const bad of ['%%%', 'x', 'abc-not-a-link'])
    assert.deepEqual(decode(`#j1=${bad}&limit=2b`, DEFAULTS, coder), {
      work: null,
      options: DEFAULTS,
    });
  assert.equal(decode('#files=' + toBase64('[]'), DEFAULTS).work, null);
});

test('arguments split on spaces, with quotes grouping', () => {
  assert.deepEqual(words(''), []);
  assert.deepEqual(words('a  b'), ['a', 'b']);
  assert.deepEqual(words(`"x y" 'z w' q`), ['x y', 'z w', 'q']);
});

test('format settings are written as a [format] table, and only known values are', () => {
  assert.equal(
    formatConfig({ ...DEFAULTS, indent: '2', braces: 'preserve' }),
    '[format]\nindent-width = 2\nbrace-style = "preserve"\n',
  );
  assert.match(
    formatConfig({ ...DEFAULTS, indent: '99', braces: 'x"' }),
    /= 4\nbrace-style = "same_line"/,
  );
});

const tree: Workspace = {
  files: { 'main.jai': 'a', 'src/b.jai': 'b', 'src/deep/c.jai': '', 'Z.md': 'z' },
  active: 'src/b.jai',
  example: '',
};
const shown = (work: Workspace, closed: string[] = []) =>
  rows(work, new Set(closed)).map((r) => `${r.kind}:${r.depth}:${r.path}`);

test('the file list shows folders first, then files, sorted, indented by depth', () => {
  assert.deepEqual(shown(tree), [
    'dir:0:src',
    'dir:1:src/deep',
    'file:2:src/deep/c.jai',
    'file:1:src/b.jai',
    'file:0:main.jai',
    'file:0:Z.md',
  ]);
  assert.deepEqual(shown(tree, ['src']), ['dir:0:src', 'file:0:main.jai', 'file:0:Z.md']);
});

test('an empty folder shows until a file lands in it', () => {
  const work = added(tree, 'new', true);
  assert.deepEqual(work.folders, ['new']);
  assert.ok(shown(work).includes('dir:0:new'));
  const filled = added(work, 'new/x.jai', false);
  assert.deepEqual(filled.folders, []);
  assert.equal(filled.active, 'new/x.jai');
  assert.ok(shown(filled).includes('file:1:new/x.jai'));
  assert.deepEqual(added(added(tree, 'a', true), 'a/b', true).folders, ['a/b']);
});

test('a new file with slashes makes its folders, and the open file stays for a folder', () => {
  const work = added(tree, 'x/y/z.jai', false);
  assert.ok(shown(work).includes('dir:1:x/y'));
  assert.equal(added(tree, 'q', true).active, tree.active);
});

test('names are checked before they are added', () => {
  const folders = { ...tree, folders: ['empty'] };
  assert.match(addProblem(tree, ''), /must be provided/);
  assert.match(addProblem(tree, '   '), /must be provided/);
  assert.match(addProblem(tree, '/a.jai'), /slash/);
  assert.match(addProblem(tree, 'a/'), /slash/);
  assert.match(addProblem(tree, 'a/../b.jai'), /"\.\."/);
  assert.match(addProblem(tree, '../b.jai'), /"\.\."/);
  assert.match(addProblem(tree, 'a//b.jai'), /empty part/);
  assert.match(addProblem(tree, 'main.jai'), /already exists/);
  assert.match(addProblem(tree, 'src'), /already exists/);
  assert.match(addProblem(folders, 'empty'), /already exists/);
  assert.match(addProblem(tree, 'main.jai/x.jai'), /is a file/);
  assert.equal(addProblem(tree, 'src/new.jai'), '');
});

test('a rename keeps its own name free, and a folder cannot move into itself', () => {
  assert.equal(addProblem(tree, 'main.jai', 'main.jai'), '');
  assert.equal(addProblem(tree, 'lib', 'src'), '');
  assert.match(addProblem(tree, 'src/deep/src', 'src'), /into itself/);
  assert.match(addProblem(tree, 'Z.md', 'main.jai'), /already exists/);
});

test('renaming a file or a folder moves every path under it and keeps the order', () => {
  const file = moved(tree, 'main.jai', 'app.jai');
  assert.deepEqual(Object.keys(file.files), ['app.jai', 'src/b.jai', 'src/deep/c.jai', 'Z.md']);
  const folder = moved(tree, 'src', 'lib');
  assert.deepEqual(Object.keys(folder.files), ['main.jai', 'lib/b.jai', 'lib/deep/c.jai', 'Z.md']);
  assert.equal(folder.active, 'lib/b.jai');
  assert.equal(folder.files['lib/b.jai'], 'b');
  const empty = moved({ ...tree, folders: ['e/f'] }, 'e', 'g');
  assert.deepEqual(empty.folders, ['g/f']);
});

test('deleting a folder takes its files, and the open file moves on', () => {
  const work = removed(tree, 'src');
  assert.deepEqual(Object.keys(work.files), ['main.jai', 'Z.md']);
  assert.equal(work.active, 'main.jai');
  assert.equal(removed(tree, 'Z.md').active, 'src/b.jai');
  assert.deepEqual(removed({ ...tree, folders: ['e'] }, 'e').folders, []);
  assert.ok(removesAll({ ...tree, files: { 'src/b.jai': '' } }, 'src'));
  assert.ok(!removesAll(tree, 'src'));
});

test('a deletion asks only when a file has text', () => {
  assert.deepEqual(holds(tree, 'src'), { count: 2, text: true });
  assert.deepEqual(holds(tree, 'src/deep'), { count: 1, text: false });
});

test('empty folders survive the saved workspace and are dropped from an address', () => {
  const work = added(tree, 'keep', true);
  assert.deepEqual(JSON.parse(JSON.stringify(work)).folders, ['keep']);
  assert.equal(decode(encode(work, DEFAULTS, coder), DEFAULTS, coder).work?.folders, undefined);
});

test('a link gets a space of its own, kept while it holds the same files', async () => {
  const read = { files: { 'main.jai': 'a' }, active: 'main.jai', example: 'saver' };
  const linked = fromLink(read, { ...one, space: exampleSpace('saver') });
  const space = await spaceOf(linked);
  assert.match(space, /^playground\/link\/[0-9a-f]{64}$/);
  const other = { files: { 'main.jai': 'b' }, active: 'main.jai', example: 'saver' };
  assert.notEqual(await spaceOf(fromLink(other, linked)), space);
  // The page's own address after a reload, with the same files, keeps the space saved with them.
  const saved = { ...read, files: { 'main.jai': 'a' }, space: exampleSpace('saver') };
  assert.equal(await spaceOf(fromLink(read, saved)), 'playground/example/saver');
  assert.equal(await spaceOf(one), 'playground/scratch');
});
