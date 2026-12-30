// The packed form of a playground link (crates/jacket/src/doc/site/assets/playground-link.mjs).
// Links are kept forever, so the ones below must always open and always be made the same way. When
// one of these fails, undo the change to the coder or its data: a new format needs a new key.
import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import {
  MAX_BYTES,
  packFiles,
  unpackFiles,
} from '../../crates/jacket/src/doc/site/assets/playground-link.mjs';
import { SAMPLE, WEIGHTS } from '../../crates/jacket/src/doc/site/assets/playground-link-data.mjs';

const main = (text: string) => ({ files: { 'main.jai': text }, active: 'main.jai' });

const HELLO = '#import "Basic";\n\nmain :: () {\n    print("Hello, world!\\n");\n}\n';

const SHAPES = `#import "Basic";
#import "Math";

Shape :: struct {
    name: string;
    sides: [..] float;
}

perimeter :: (shape: Shape) -> float {
    total := 0.0;
    for shape.sides total += it;
    return total;
}

main :: () {
    square := Shape.{ name = "square" };
    defer array_free(square.sides);
    for 1..4 array_add(*square.sides, 2.5);

    print("% has a perimeter of %\\n", square.name, perimeter(square));
}
`;

const SEVERAL = {
  files: {
    'main.jai':
      '#import "Basic";\n#load "src/greet.jai";\n\nmain :: () {\n    greet("Zoë ✓ 😀");\n}\n',
    'src/greet.jai': 'greet :: (name: string) {\n    print("Hello, %!\\n", name);\n}\n',
    'notes.md': '',
  },
  active: 'src/greet.jai',
};

const LINKS: [string, { files: Record<string, string>; active: string }, string][] = [
  ['the first program', main(HELLO), 'yXed'],
  [
    'a small program',
    main(SHAPES),
    'ioZqmVD3VvobMAKkqtIr4EK5NAGQCqTj-eiiKDRXUCSTc2YyE1_yUOEXGrCPGtxd5DQJoFHcQFG8GrV3Oq5Cih7orowXIqg69fzwM5WEeKdDXlqCyzryNhxz6suyux',
  ],
  [
    'several files',
    SEVERAL,
    'M7_73mrsIa0oEjIP_ePlp4K3SAgl1B3NtGyLLCs6MIoZH_jCP64fph18fO4_Mbl8jXUNSUrFNpIJEzJgnPk',
  ],
  ['nothing', main(''), 'YF_9'],
  [
    'text that is not Jai',
    main('\0\x01\x04 \ufeff\r\n~`${x}` 漢字'),
    '3d_519xoc95uvnb18HSE3eVZwvC4d9dcFO_4cG',
  ],
];

test('the sample and the weights are the ones every link was made with', () => {
  const hash = createHash('sha256')
    .update(SAMPLE + WEIGHTS)
    .digest('hex');
  assert.equal(hash, '2bb46dc2462afcf25150c60c6b1718883d0c65aa9131c9d26e7371fcf9843910');
});

for (const [name, work, link] of LINKS)
  test(`a link made before still opens and is still made the same way: ${name}`, () => {
    assert.deepEqual(unpackFiles(link), work);
    assert.equal(packFiles(work), link);
  });

/** Numbers that look random and are the same in every run. */
function numbers(seed: number) {
  let state = seed;
  return (below: number) => {
    state = (Math.imul(state, 1103515245) + 12345) & 0x7fffffff;
    return (state >>> 8) % below;
  };
}

test('any text comes back as it was, in letters a chat app keeps in a link', () => {
  const next = numbers(1);
  const pieces = [
    'main',
    ' :: ',
    '\n',
    '\t',
    '    ',
    '%',
    '"',
    '\\',
    'é',
    '漢',
    '😀',
    '\0',
    '\x02',
  ];
  for (let round = 0; round < 60; round++) {
    let text = '';
    for (let n = next(80); n > 0; n--)
      text += next(4) ? pieces[next(pieces.length)] : String.fromCharCode(next(0xd800));
    const link = packFiles(main(text)) ?? assert.fail('too large');
    assert.match(link, /^([\w-]*[A-Za-z0-9])?$/);
    assert.deepEqual(unpackFiles(link), main(text));
  }
});

test('file names, their order and the open file survive', () => {
  const work = {
    files: { 'b.jai': '1', 'a/ü \x03.jai': '\x01', __proto__: 'x', 'main.jai': '' },
    active: '__proto__',
  };
  Object.defineProperty(work.files, '__proto__', { value: 'x', enumerable: true });
  const read = unpackFiles(packFiles(work) ?? '');
  assert.deepEqual(Object.entries(read?.files ?? {}), Object.entries(work.files));
  assert.equal(read?.active, '__proto__');
  const other = { files: { 'only.jai': 'x' }, active: 'only.jai' };
  assert.deepEqual(unpackFiles(packFiles(other) ?? ''), other);
});

/** Whether a link opens. Bytes that are not text throw, which the page takes as a broken link. */
function opens(packed: string) {
  try {
    return unpackFiles(packed) !== null;
  } catch {
    return false;
  }
}

test('a link that was cut short or changed does not open', () => {
  const link = LINKS[1][2];
  assert.ok(opens(link));
  for (let end = 1; end < link.length; end += 5) assert.ok(!opens(link.slice(0, end)), `${end}`);
  for (let at = 0; at < link.length; at += 11)
    assert.ok(!opens(link.slice(0, at) + (link[at] === 'x' ? 'y' : 'x') + link.slice(at + 1)));
  for (const bad of ['', '%%%', '.' + link, link.toLowerCase()]) assert.ok(!opens(bad), bad);
  // What a chat app or a sentence puts after a link does no harm.
  for (const end of ['.', ')', '**', '%20', 'A']) assert.ok(opens(link + end), end);
});

test('a link holds no more than its limit, and a hostile one stops there', () => {
  assert.equal(packFiles(main('x'.repeat(MAX_BYTES))), null);
  assert.equal(packFiles(main('é'.repeat(MAX_BYTES / 2))), null);
  const most = main('x'.repeat(MAX_BYTES - 1));
  const link = packFiles(most) ?? assert.fail('too large');
  assert.ok(link.length < 40);
  assert.ok(unpackFiles(link)?.files['main.jai'] === most.files['main.jai']);
  // Zeros mean the byte 255 again and again, so this text never ends.
  assert.equal(unpackFiles('A'), null);
});
