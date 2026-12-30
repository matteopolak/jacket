// @ts-check
// The short form of a playground link: `j1=` and the workspace, packed by a coder that knows Jai.
// The page fetches this file when the first link is made or opened.
//
// The coder guesses each bit of the text and writes only what the guess got wrong. Six short
// contexts, such as the last two bytes or the word so far, each look up what followed them before,
// in the text and in SAMPLE, a few pages of Jai. WEIGHTS says how far to trust each of them. They
// were learned ahead of time (tools/browser/train_playground_link.ts), so nothing is learned from
// SAMPLE when a link opens: it is only indexed, and a context is counted when it first comes up.
//
// Links are kept forever, and both ends must make the same guesses. Every number, SAMPLE, WEIGHTS
// and every step below is therefore part of the `j1` format. To change any of them, add a new key
// beside `j1` and keep this one for reading; tools/browser/test_playground_link.ts holds links that
// must always open. The arithmetic is `+ - * /` alone, which the language fixes to the last bit.
// `Math.exp` and `Math.log` may differ between browsers, so they are not used.

import { SAMPLE, WEIGHTS } from './playground-link-data.mjs';

/** @typedef {{ files: Record<string, string>, active: string }} Files */

// The most bytes a link holds, which bounds what opening a hostile one costs.
export const MAX_BYTES = 1 << 16;

// Characters that mark the parts of a packed workspace. The same characters in a file are escaped.
const END = '\0';
const FILE = '\x01';
const OPEN_FILE = '\x02';
const TEXT = '\x03';
const ESCAPE = '\x04';

// The model ---------------------------------------------------------------------------------------

// Guesses from the bytes before: the last 0, 1, 2 and 3, the kinds of the last 6, the word so far.
const CONTEXTS = 6;
// Room for what followed a context: sixteen slots each, one for every start of half a byte.
const PLACES = 1 << 15;
// How much of the sample is looked at for one context: this many places, for this many finds.
const LOOK = 200;
const FIND = 64;

// Where the weights of a guess are, by how often its slot was seen and how sure it is, by the kind
// of the last byte, and by whether a word or a match goes on. Last, the weight of a match by length.
const BY_KIND = CONTEXTS * 12;
const BY_STATE = BY_KIND + CONTEXTS * 17;
const BY_LENGTH = BY_STATE + CONTEXTS * 6;
export const WEIGHT_COUNT = BY_LENGTH + 13;

/** @param {number} x */
function mix(x) {
  let y = Math.imul(x ^ (x >>> 15), 0x2c1b3c6d);
  y = Math.imul(y ^ (y >>> 12), 0x297a2d39);
  return y ^ (y >>> 15);
}

// The chance a score stands for: 1 / (1 + e to the -score).
/** @param {number} score */
function chanceOf(score) {
  let power = 1 - score / 4096;
  for (let i = 0; i < 12; i++) power *= power;
  return 1 / (1 + power);
}

// The score of each chance, in 4096 steps: the inverse of `chanceOf`.
const SCORES = new Float64Array(4096);
for (let i = 0, score = -12; i < 4096; i++) {
  while (chanceOf(score) < (i + 0.5) / 4096) score += 1 / 64;
  SCORES[i] = score;
}

// How far a slot moves to what it saw, by how often it was seen.
const RATES = Float64Array.from({ length: 256 }, (_, i) => 1 / Math.min(i + 1.3, 30));

// 1 for a digit, 2 for a small letter or `_`, 3 for a capital, else more.
const KINDS = Uint8Array.from({ length: 256 }, (_, byte) => {
  const c = String.fromCharCode(byte);
  if (/[0-9]/.test(c)) return 1;
  if (/[a-z_]/.test(c)) return 2;
  return /[A-Z]/.test(c) ? 3 : 5 + ' \n(){};:,."='.indexOf(c);
});

// Reads `sample` and returns the function that codes one more byte. For each bit it calls `pick`
// with the chance of a 1 and learns from the bit it returns, moving `weights` at `rate`.
/**
 * @param {string} sample @param {Float64Array} weights @param {number} rate @param {(chance: number) => number} pick
 */
export function coder(sample, weights, rate, pick) {
  const text = new Uint8Array(sample.length + MAX_BYTES);
  let size = 0;
  let recent = 0;
  let kinds = 0;
  let word = 0;
  let match = 0;
  let matchAt = 0;
  // Where the last four bytes were seen before.
  const ends = new Int32Array(65536);

  // The sample's contexts, each with the one before it that has the same low bits.
  const contexts = new Int32Array(CONTEXTS);
  const known = new Int32Array(sample.length * CONTEXTS);
  const earlier = new Int32Array(sample.length * CONTEXTS);
  const newest = new Int32Array(1 << 14);

  // Which context has each place.
  const owners = new Int32Array(PLACES);
  // The chance of a 1 in each slot, less a half.
  const chances = new Float32Array(PLACES * 16);
  // How often each slot was seen.
  const seen = new Uint8Array(PLACES * 16);
  const slots = new Int32Array(CONTEXTS);
  const scores = new Float64Array(CONTEXTS);
  const used = new Int32Array(CONTEXTS);
  const found = new Uint8Array(FIND);

  function setContexts() {
    const last = recent & 255;
    contexts[0] = 0;
    contexts[1] = last;
    contexts[2] = recent & 0xffff;
    contexts[3] = recent & 0xffffff;
    contexts[4] = kinds;
    contexts[5] = mix(word) + last;
    for (let i = 0; i < CONTEXTS; i++)
      contexts[i] = mix(contexts[i] + Math.imul(i + 1, 0x3d4d51cb));
  }

  /** @param {number} byte */
  function add(byte) {
    const kind = KINDS[byte];
    text[size++] = byte;
    recent = (recent << 8) | byte;
    kinds = ((kinds << 5) | (kind > 3 ? 4 + (byte % 28) : kind)) & 0x3fffffff;
    word = kind < 4 || byte > 127 ? mix(word + byte) | 1 : 0;
    if (match && text[matchAt] === byte) {
      match++;
      matchAt++;
    } else match = 0;
    const end = mix(recent) & 65535;
    if (!match && ends[end]) {
      matchAt = ends[end];
      while (match < 32 && match < matchAt && text[matchAt - 1 - match] === text[size - 1 - match])
        match++;
      if (match < 4) match = 0;
    }
    ends[end] = size;
  }

  // Counts what the sample has after context `i`, as if it had been seen once.
  /** @param {number} i @param {number} place @param {number} half 0, or the first half after a 1 */
  function recall(i, place, half) {
    let count = 0;
    let at = newest[contexts[i] & 16383];
    for (let look = LOOK; at && look && count < FIND; look--) {
      const byte = text[Math.floor((at - 1) / CONTEXTS)];
      if (known[at - 1] === contexts[i] && (!half || byte >> 4 === half - 16))
        found[count++] = 16 | (half ? byte & 15 : byte >> 4);
      at = earlier[at - 1];
    }
    if (!count) return;
    while (count--)
      for (let shift = 4; shift > 0; shift--) {
        const slot = place + (found[count] >> shift);
        const bit = (found[count] >> (shift - 1)) & 1;
        chances[slot] += (bit - 0.5 - chances[slot]) * RATES[seen[slot]++];
      }
    for (let slot = place; slot < place + 16; slot++) if (seen[slot]) seen[slot] = 1;
  }

  // Finds the slots for the next half of a byte.
  /** @param {number} half 0, or the first half after a 1 */
  function setSlots(half) {
    for (let i = 0; i < CONTEXTS; i++) {
      const owner = half ? mix(contexts[i] + half) : contexts[i];
      const at = owner & (PLACES - 1);
      const place = at * 16;
      slots[i] = place;
      if (owners[at] === owner) continue;
      if (owners[at]) {
        chances.fill(0, place, place + 16);
        seen.fill(0, place, place + 16);
      }
      owners[at] = owner;
      recall(i, place, half);
    }
  }

  for (let n = 0; n < sample.length; n++) {
    setContexts();
    for (let i = 0; i < CONTEXTS; i++) {
      const at = n * CONTEXTS + i;
      const low = contexts[i] & 16383;
      known[at] = contexts[i];
      earlier[at] = newest[low];
      newest[low] = at + 1;
    }
    add(sample.charCodeAt(n));
  }

  return () => {
    setContexts();
    setSlots(0);
    const byKind = BY_KIND + KINDS[recent & 255] * CONTEXTS;
    let bits = 1;
    let half = 1;
    for (let n = 0; n < 8; n++) {
      // The next bit of the text that followed the longest match, if its bits agree so far.
      if (match && (text[matchAt] | 256) >> (8 - n) !== bits) match = 0;
      const expected = (text[matchAt] >> (7 - n)) & 1;
      const vote = expected ? 4 : -4;
      const byLength = BY_LENGTH + (match < 16 ? match >> 1 : Math.min(12, (match >> 2) + 4));
      const byState = BY_STATE + ((match ? (match < 16 ? 2 : 4) : 0) + (word ? 1 : 0)) * CONTEXTS;

      let sum = match ? vote * weights[byLength] : 0;
      for (let i = 0; i < CONTEXTS; i++) {
        const slot = slots[i] + half;
        const count = Math.min(seen[slot], 4);
        const score = count ? SCORES[Math.floor(chances[slot] * 4095.99 + 2048)] : 0;
        const sure = Math.abs(score);
        used[i] = i * 12 + (count ? count - 1 : 0) * 3 + (sure > 4 ? 2 : sure > 2 ? 1 : 0);
        scores[i] = score;
        sum += score * (weights[used[i]] + weights[byKind + i] + weights[byState + i]);
      }
      const chance = chanceOf(Math.max(-11, Math.min(11, sum)));
      const bit = pick(chance);

      const step = (bit - chance) * rate;
      if (match) {
        weights[byLength] += step * vote;
        if (bit !== expected) match = 0;
      }
      for (let i = 0; i < CONTEXTS; i++) {
        const slot = slots[i] + half;
        weights[used[i]] += step * scores[i];
        weights[byKind + i] += step * scores[i];
        weights[byState + i] += step * scores[i];
        chances[slot] += (bit - 0.5 - chances[slot]) * RATES[seen[slot]];
        if (seen[slot] < 255) seen[slot]++;
      }
      bits = bits * 2 + bit;
      half = half * 2 + bit;
      if (n === 3) {
        setSlots(bits);
        half = 1;
      }
    }
    add(bits & 255);
    return bits & 255;
  };
}

// The coder every link is made and opened with.
/** @param {(chance: number) => number} pick */
const linkCoder = (pick) =>
  coder(
    SAMPLE,
    Float64Array.from(WEIGHTS, (c) => (DIGITS.indexOf(c) - 16) / 32),
    0.002,
    pick,
  );

// The link's characters ---------------------------------------------------------------------------
// The arithmetic coder narrows a range of 48-bit numbers, eight base-64 digits, and writes a digit
// as soon as both ends agree on it. Numbers of this size are exact.

const DIGITS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_';
const TOP = 2 ** 42;
const WHOLE = 2 ** 48;

// The range, narrowed by each bit. `shift` is called for each digit that leaves it.
class Range {
  low = 0;
  high = WHOLE - 1;

  /** @param {(digit: number) => void} shift */
  constructor(shift) {
    this.shift = shift;
  }

  // The last number that means a 1.
  /** @param {number} chance */
  split(chance) {
    return this.low + Math.floor((this.high - this.low) * chance);
  }

  /** @param {number} split @param {number} bit */
  narrow(split, bit) {
    if (bit) this.high = split;
    else this.low = split + 1;
    for (;;) {
      const digit = Math.floor(this.low / TOP);
      if (digit !== Math.floor(this.high / TOP)) return;
      this.low = (this.low - digit * TOP) * 64;
      this.high = (this.high - digit * TOP) * 64 + 63;
      this.shift(digit);
    }
  }
}

// Two digits that say whether a link still holds the text it was made from.
/** @param {Uint8Array} bytes */
function check(bytes) {
  let sum = 1;
  for (const byte of bytes) sum = mix(sum + byte);
  return DIGITS[(sum >>> 6) & 63] + DIGITS[sum & 63];
}

/** @param {Uint8Array} bytes the text, with END last */
function pack(bytes) {
  let out = '';
  const range = new Range((digit) => {
    out += DIGITS[digit];
  });
  let byte = 0;
  let left = 0;
  const next = linkCoder((chance) => {
    const bit = (byte >> --left) & 1;
    range.narrow(range.split(chance), bit);
    return bit;
  });
  for (byte of bytes) {
    left = 8;
    next();
  }
  // The fewest digits that name a number in the range. Digits that are not there read as zeros.
  let unit = WHOLE;
  let number = 0;
  if (range.low > 0)
    do {
      unit /= 64;
      number = Math.ceil(range.low / unit) * unit;
    } while (number > range.high);
  for (let at = TOP; at >= unit; at /= 64) out += DIGITS[Math.floor(number / at) % 64];
  out = out.replace(/A+$/, '');
  // The check goes first, so it is still there when the end of a link is not.
  out = check(bytes) + out;
  // Chat apps leave a last `-` or `_` out of the link they make.
  return /[-_]$/.test(out) ? out + 'A' : out;
}

// The bytes `pack` was given, or null when `packed` is not what it returned.
/** @param {string} packed */
function unpack(packed) {
  let at = 2;
  const digit = () => (at < packed.length ? DIGITS.indexOf(packed[at++]) : 0);
  let number = 0;
  for (let i = 0; i < 8; i++) number = number * 64 + digit();
  const range = new Range((gone) => {
    number = (number - gone * TOP) * 64 + digit();
  });
  const next = linkCoder((chance) => {
    const split = range.split(chance);
    const bit = number <= split ? 1 : 0;
    range.narrow(split, bit);
    return bit;
  });
  const bytes = new Uint8Array(MAX_BYTES);
  for (let size = 0; size < MAX_BYTES; size++) {
    bytes[size] = next();
    if (bytes[size]) continue;
    const read = bytes.subarray(0, size + 1);
    return check(read) === packed.slice(0, 2) ? read : null;
  }
  return null;
}

// The workspace -----------------------------------------------------------------------------------

/** @param {string} text */
const escaped = (text) =>
  // oxlint-disable-next-line no-control-regex
  text.replace(/[\0-\x04]/g, (c) => ESCAPE + String.fromCharCode(c.charCodeAt(0) + 64));

/** @param {string} text */
const unescaped = (text) =>
  // oxlint-disable-next-line no-control-regex
  text.replace(/\x04(.)/g, (_, c) => String.fromCharCode(c.charCodeAt(0) - 64));

// The files as the value of `j1=`, or null when they are too large for one. A lone `main.jai` is
// its text; otherwise each file is its name and its text.
/** @param {Files} work @returns {string | null} */
export function packFiles(work) {
  const entries = Object.entries(work.files);
  const text =
    entries.length === 1 && entries[0][0] === 'main.jai'
      ? escaped(entries[0][1])
      : entries
          .map(
            ([name, body]) =>
              (name === work.active ? OPEN_FILE : FILE) + escaped(name) + TEXT + escaped(body),
          )
          .join('');
  // No character is less than a byte, so a text this long is not worth turning into bytes.
  if (text.length >= MAX_BYTES) return null;
  const bytes = new TextEncoder().encode(text + END);
  return bytes.length > MAX_BYTES ? null : pack(bytes);
}

// The files `packFiles` was given, or null when `packed` was cut short or changed on its way.
/** @param {string} packed @returns {Files | null} */
export function unpackFiles(packed) {
  // A full stop or a bracket after the link may have come along with it.
  const bytes = unpack(/^[\w-]*/.exec(packed)?.[0] ?? '');
  if (!bytes) return null;
  const text = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true })
    .decode(bytes)
    .slice(0, -1);
  if (text[0] !== FILE && text[0] !== OPEN_FILE)
    return { files: { 'main.jai': unescaped(text) }, active: 'main.jai' };
  /** @type {[string, string][]} */
  const entries = [];
  let active = '';
  // oxlint-disable-next-line no-control-regex
  for (const [, mark, name, body] of text.matchAll(/([\x01\x02])([^\x03]*)\x03([^\x01\x02]*)/g)) {
    entries.push([unescaped(name), unescaped(body)]);
    if (mark === OPEN_FILE) active = unescaped(name);
  }
  if (!entries.length) return null;
  const files = Object.fromEntries(entries);
  return { files, active: active in files ? active : entries[0][0] };
}
