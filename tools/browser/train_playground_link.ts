// Learns the weights of the playground's link coder (WEIGHTS in
// crates/jacket/src/doc/site/assets/playground-link-data.mjs) from this repository's Jai programs
// and prints them. Run it only to make a new link format: the weights are part of `j1`, so new
// ones beside the old sample would break every link made so far.
//
//     node tools/browser/train_playground_link.ts
import { readFile, readdir } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { WEIGHT_COUNT, coder } from '../../crates/jacket/src/doc/site/assets/playground-link.mjs';
import { SAMPLE } from '../../crates/jacket/src/doc/site/assets/playground-link-data.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const PROGRAMS = 1500;
const ROUNDS = 3;

/** A number for a file's name, to mix the folders in the same order in every run. */
const order = (name: string) =>
  [...name].reduce((sum, c) => Math.imul(sum ^ c.charCodeAt(0), 0x01000193), 0x811c9dc5) >>> 0;

/** Small whole programs, without the comments that tell the test runner what to expect. */
async function programs(): Promise<string[]> {
  const found = [];
  for (const folder of ['tests', 'stdlib'])
    for (const name of await readdir(path.join(root, folder), { recursive: true })) {
      if (!name.endsWith('.jai') || /negative|fixtures|generated/.test(name)) continue;
      const text = (await readFile(path.join(root, folder, name), 'utf8')).replace(
        /^\/\/(=|\||.*Cites:|.*Sources?:| test:|.*Ours).*\n/gm,
        '',
      );
      if (/^main\s*::/m.test(text) && text.length > 40 && text.length < 3000)
        found.push({ name, text });
    }
  return found
    .toSorted((a, b) => order(a.name) - order(b.name) || (a.name < b.name ? -1 : 1))
    .slice(0, PROGRAMS)
    .map((program) => program.text);
}

const weights = new Float64Array(WEIGHT_COUNT).fill(0.25);
const texts = await programs();
const steps = texts.length * ROUNDS;
for (let step = 0; step < steps; step++) {
  let byte = 0;
  let left = 0;
  const rate = 0.02 / (1 + step / 40) + 0.003 * (1 - step / steps) + 0.0002;
  const next = coder(SAMPLE, weights, rate, () => (byte >> --left) & 1);
  for (byte of new TextEncoder().encode(texts[step % texts.length] + '\0')) {
    left = 8;
    next();
  }
}

const DIGITS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_';
const letter = (weight: number) => DIGITS[Math.max(0, Math.min(63, Math.round(weight * 32) + 16))];
console.error(
  `${texts.length} programs, weights ${Math.min(...weights)} to ${Math.max(...weights)}`,
);
console.log(Array.from(weights, letter).join(''));
