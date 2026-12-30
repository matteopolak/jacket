// @ts-check
// The short form of a playground link: `j1=` and the workspace, packed by a coder that knows Jai.
//
// The coder guesses each bit of the text from the bytes before it, and writes only what the guess
// got wrong (a context-mixing model driving an arithmetic coder). Before the first byte it reads
// SAMPLE, 23 KB of Jai, so even a tiny program starts from good guesses.
//
// Links are kept forever, and both ends must make the same guesses. Every number, every line of
// SAMPLE and every step below is therefore part of the `j1` format. To change any of them, add a
// new key beside `j1` and keep this one for reading; tools/browser/test_playground_link.ts holds
// links that must always open. The arithmetic is `+ - * /` alone, which the language fixes to the
// last bit. `Math.exp` and `Math.log` may differ between browsers, so they are not used.

import { SAMPLE } from './playground-link-sample.mjs';

/** @typedef {{ files: Record<string, string>, active: string }} Files */

/** The most bytes a link holds, which bounds what opening a hostile one costs. */
export const MAX_BYTES = 1 << 16;

// Characters that mark the parts of a packed workspace. The same characters in a file are escaped.
const END = '\0';
const FILE = '\x01';
const OPEN_FILE = '\x02';
const TEXT = '\x03';
const ESCAPE = '\x04';

// The model ---------------------------------------------------------------------------------------

/** Guesses from the bytes before: the last 0, 1, 2, 3 and 5, the word so far, the last 6 kinds. */
const CONTEXTS = 7;
/** What the mixer weighs: a guess from each context, one from the longest match, and a constant. */
const INPUTS = CONTEXTS + 2;
const SLOTS = 1 << 20;
/** How many times a slot was seen, up to which its guess is weighed on its own. */
const SEEN = 24;
const LONGEST = 32;
const SHORTEST = 4;
const STEPS = 33;

/** e to the `x`. @param {number} x */
function exp(x) {
  let y = 1 + x / 4096;
  for (let i = 0; i < 12; i++) y *= y;
  return y;
}

/** The chance for each score from -12 to 12, in 4096 steps. */
const CHANCES = Float64Array.from({ length: 4098 }, (_, i) => 1 / (1 + exp(12 - (i * 24) / 4096)));

/** The chance a score stands for. @param {number} score */
function chanceOf(score) {
  const at = (score + 12) * (4096 / 24);
  const i = Math.floor(at);
  return CHANCES[i] + (CHANCES[i + 1] - CHANCES[i]) * (at - i);
}

/** The score of each chance, in 4096 steps: the inverse of `chanceOf`. */
const SCORES = Float64Array.from({ length: 4096 }, (_, i) => {
  let low = -12;
  let high = 12;
  for (let n = 0; n < 40; n++) {
    const middle = (low + high) / 2;
    if (1 / (1 + exp(-middle)) < (i + 0.5) / 4096) low = middle;
    else high = middle;
  }
  return (low + high) / 2;
});

/** How far a slot moves to what it saw, by how often it was seen. */
const RATES = Float64Array.from({ length: 256 }, (_, i) => Math.max(1 / (i + 1.4), 1 / 30));

/** @param {number} x */
function mix(x) {
  let y = Math.imul(x ^ (x >>> 15), 0x2c1b3c6d);
  y = Math.imul(y ^ (y >>> 12), 0x297a2d39);
  return y ^ (y >>> 15);
}

/** 1 for a digit, 2 for a small letter or `_`, 3 for a capital, else the byte. @param {number} b */
function kind(b) {
  if (b >= 48 && b <= 57) return 1;
  if ((b >= 97 && b <= 122) || b === 95) return 2;
  return b >= 65 && b <= 90 ? 3 : b;
}

/** What a model has learned. */
function blank() {
  const refined = new Float32Array(4096 * STEPS);
  for (let i = 0; i < refined.length; i++) refined[i] = chanceOf(((i % STEPS) - 16) * 0.74);
  return {
    /** The chance of a 1 in each slot. Sixteen slots are the bits of half a byte in one context. */
    chance: new Float32Array(SLOTS).fill(0.5),
    /** How often each slot was seen. The first of each sixteen tells contexts apart instead. */
    seen: new Uint8Array(SLOTS),
    /** The mixer's weights, by how often the slot was seen, by the bits so far, and by the last byte. */
    bySeen: new Float64Array(CONTEXTS * SEEN).fill(0.25),
    byBits: new Float64Array(6 * 256 * INPUTS),
    byLast: new Float64Array(256 * 8 * INPUTS),
    byMatch: new Float64Array(LONGEST + 1).fill(0.5, 1),
    /** How often a match of each length went on. */
    held: Float32Array.from({ length: LONGEST + 1 }, (_, i) => 1 - 1 / (i + 2)),
    /** The chance that came true after each mixed one, given the last byte. */
    refined,
    /** Where the last four bytes were seen before. */
    places: new Int32Array(65536),
    text: new Uint8Array(SAMPLE.length + MAX_BYTES + 1),
  };
}

/**
 * Goes on from what `learned` holds after `start` bytes, and returns the function that codes one
 * more. For each bit it calls `pick` with the chance of a 1 and learns from the bit it returns.
 * @param {ReturnType<typeof blank>} learned @param {number} start
 * @param {(chance: number) => number} pick
 */
function coder(learned, start, pick) {
  const { chance, seen, bySeen, byBits, byLast, byMatch, held, refined, places, text } = learned;
  const hashes = new Int32Array(CONTEXTS);
  const slots = new Int32Array(CONTEXTS);
  const scores = new Float64Array(INPUTS);
  let size = start;
  let word = 0;
  let match = 0;
  let matchAt = 0;

  /** @param {number} back */
  const last = (back) => (size >= back ? text[size - back] : 0);

  function setContexts() {
    let hash = 1;
    let kinds = 6;
    for (let back = 1; back <= 6; back++) {
      kinds = mix(kinds + kind(last(back)));
      if (back === 6) break;
      hash = mix(hash + last(back) + 1);
      if (back <= 3) hashes[back] = hash + back;
    }
    hashes[4] = hash;
    hashes[5] = mix(word + 5) + last(1);
    hashes[6] = kinds;
  }

  /** Finds the slots for the next half of a byte. @param {number} bits the byte's bits so far, after a 1 */
  function setSlots(bits) {
    for (let i = 0; i < CONTEXTS; i++) {
      const hash = mix(hashes[i] + Math.imul(bits, 0x3d4d51cb));
      const at = (hash & (SLOTS / 16 - 1)) * 16;
      const tag = (hash >>> 24) | 1;
      slots[i] = at;
      if (seen[at] === tag) continue;
      chance.fill(0.5, at, at + 16);
      seen.fill(0, at, at + 16);
      seen[at] = tag;
    }
  }

  /** @param {number} byte */
  function learnByte(byte) {
    text[size++] = byte;
    const inWord = byte > 127 || (kind(byte) >= 1 && kind(byte) <= 3 && byte > 32);
    word = inWord ? mix(word + byte) | 1 : 0;
    if (match && text[matchAt] === byte) {
      match++;
      matchAt++;
    } else match = 0;
    if (size < SHORTEST) return;
    const place = mix(last(1) | (last(2) << 8) | (last(3) << 16) | (last(4) << 24)) & 65535;
    if (!match && places[place]) {
      matchAt = places[place];
      while (match < LONGEST && match < matchAt && text[matchAt - 1 - match] === last(1 + match))
        match++;
      if (match < SHORTEST) match = 0;
    }
    places[place] = size;
  }

  return () => {
    setContexts();
    setSlots(1);
    const before = last(1);
    let bits = 1;
    let half = 1;
    for (let n = 0; n < 8; n++) {
      // The next bit of the text that followed the longest match, if its bits agree so far.
      let expected = -1;
      let length = 0;
      let score = 0;
      if (match) {
        const byte = text[matchAt] | 256;
        if (byte >> (8 - n) === bits) {
          expected = (byte >> (7 - n)) & 1;
          length = Math.min(match, LONGEST);
          score = SCORES[Math.floor(held[length] * 4095.99)];
          if (!expected) score = -score;
        } else match = 0;
      }

      const state = (word ? 1 : 0) + (length ? (length < 16 ? 2 : 4) : 0);
      const b = (state * 256 + bits) * INPUTS;
      const l = (before * 8 + n) * INPUTS;
      let sum = score * (byMatch[length] + byBits[b + CONTEXTS] + byLast[l + CONTEXTS]);
      sum += 0.3 * (byBits[b + CONTEXTS + 1] + byLast[l + CONTEXTS + 1]);
      for (let i = 0; i < CONTEXTS; i++) {
        const slot = slots[i] + half;
        const count = seen[slot];
        const s = count ? SCORES[Math.floor(chance[slot] * 4095.99)] : 0;
        scores[i] = s;
        sum += s * (bySeen[i * SEEN + Math.min(count, SEEN - 1)] + byBits[b + i] + byLast[l + i]);
      }
      scores[CONTEXTS] = score;
      scores[CONTEXTS + 1] = 0.3;

      sum = Math.max(-11.9, Math.min(11.9, sum));
      const mixed = chanceOf(sum);
      const step = (sum + 12) / 0.75;
      const low = Math.floor(step);
      const part = step - low;
      const r = (mix(before + bits * 256) & 4095) * STEPS + low;
      const came = refined[r] * (1 - part) + refined[r + 1] * part;
      const bit = pick(Math.max(1 / 65536, Math.min(65535 / 65536, (mixed + came) / 2)));

      const wrong = bit - mixed;
      for (let i = 0; i < CONTEXTS; i++) {
        const slot = slots[i] + half;
        const count = seen[slot];
        bySeen[i * SEEN + Math.min(count, SEEN - 1)] += wrong * 0.003 * scores[i];
        chance[slot] += (bit - chance[slot]) * RATES[count];
        if (count < 255) seen[slot] = count + 1;
      }
      for (let i = 0; i < INPUTS; i++) {
        byBits[b + i] += wrong * 0.003 * scores[i];
        byLast[l + i] += wrong * 0.003 * scores[i];
      }
      byMatch[length] += wrong * 0.003 * score;
      refined[r] += (bit - refined[r]) * 0.02 * (1 - part);
      refined[r + 1] += (bit - refined[r + 1]) * 0.02 * part;
      if (length) {
        held[length] += ((bit === expected ? 1 : 0) - held[length]) * 0.015;
        if (bit !== expected) match = 0;
      }

      bits = bits * 2 + bit;
      half = half * 2 + bit;
      if (n === 3) {
        half = 1;
        setSlots(bits);
      }
    }
    learnByte(bits & 255);
    return bits & 255;
  };
}

/** @type {ReturnType<typeof blank> | null} */
let taught = null;

/** Reads SAMPLE, once. It takes longer than packing most programs, so the page does it early. */
export function warmUp() {
  if (taught) return taught;
  const learned = blank();
  let byte = 0;
  let left = 0;
  const next = coder(learned, 0, () => (byte >> --left) & 1);
  for (let i = 0; i < SAMPLE.length; i++) {
    byte = SAMPLE.charCodeAt(i);
    left = 8;
    next();
  }
  taught = learned;
  return learned;
}

/** A copy of what the model knows after SAMPLE, for one link to change. */
const fresh = () =>
  /** @type {ReturnType<typeof blank>} */ (
    Object.fromEntries(Object.entries(warmUp()).map(([name, table]) => [name, table.slice()]))
  );

// The link's characters ---------------------------------------------------------------------------
// The arithmetic coder narrows a range of 48-bit numbers, eight base-64 digits, and writes a digit
// as soon as both ends agree on it. Numbers of this size are exact.

const DIGITS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_';
const TOP = 2 ** 42;
const WHOLE = 2 ** 48;

/** The range, narrowed by each bit. `shift` is called for each digit that leaves it. */
class Range {
  low = 0;
  high = WHOLE - 1;

  /** @param {(digit: number) => void} shift */
  constructor(shift) {
    this.shift = shift;
  }

  /** The last number that means a 1. @param {number} chance */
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

/** Two digits that say whether a link still holds the text it was made from. @param {Uint8Array} bytes */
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
  const next = coder(fresh(), SAMPLE.length, (chance) => {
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

/** The bytes `pack` was given, or null when `packed` is not what it returned. @param {string} packed */
function unpack(packed) {
  let at = 2;
  const digit = () => (at < packed.length ? DIGITS.indexOf(packed[at++]) : 0);
  let number = 0;
  for (let i = 0; i < 8; i++) number = number * 64 + digit();
  const range = new Range((gone) => {
    number = (number - gone * TOP) * 64 + digit();
  });
  const next = coder(fresh(), SAMPLE.length, (chance) => {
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

/**
 * The files as the value of `j1=`, or null when they are too large for one. A lone `main.jai` is
 * its text; otherwise each file is its name and its text.
 * @param {Files} work @returns {string | null}
 */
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

/**
 * The files `packFiles` was given, or null when `packed` was cut short or changed on its way.
 * @param {string} packed @returns {Files | null}
 */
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
