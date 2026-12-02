// @ts-check
// Bracket matching for the editors: the book's and the playground's. Only brackets in code count;
// those in strings, here-strings (`#string END`) and comments (`//`, nested `/* */`) do not.

const OPENS = '([{';
const CLOSES = ')]}';

/**
 * For each bracket in code, the offset of the bracket it pairs with, or -1 when it has none: a
 * closing bracket of the wrong kind leaves the open one waiting, so `( ] )` pairs the parentheses.
 * @param {string} text
 * @returns {Map<number, number>}
 */
export function bracketPairs(text) {
  /** @type {Map<number, number>} */
  const pairs = new Map();
  /** @type {number[]} */
  const open = [];
  let at = 0;
  while (at < text.length) {
    const c = text[at];
    if (c === '/' && text[at + 1] === '/') {
      at = lineEnd(text, at);
    } else if (c === '/' && text[at + 1] === '*') {
      at = commentEnd(text, at);
    } else if (c === '"') {
      at = stringEnd(text, at);
    } else if (c === '#' && text.startsWith('#string', at) && !/\w/.test(text[at + 7] ?? '')) {
      at = hereStringEnd(text, at + 7);
    } else if (OPENS.includes(c)) {
      pairs.set(at, -1);
      open.push(at);
      at++;
    } else if (CLOSES.includes(c)) {
      const top = open[open.length - 1];
      if (top !== undefined && OPENS.indexOf(text[top]) === CLOSES.indexOf(c)) {
        open.pop();
        pairs.set(top, at);
        pairs.set(at, top);
      } else {
        pairs.set(at, -1);
      }
      at++;
    } else {
      at++;
    }
  }
  return pairs;
}

/** @type {{ text: string, pairs: Map<number, number> } | null} */
let last = null;

/**
 * The bracket beside the caret at `offset` and the one it pairs with, as their offsets: the
 * bracket just before the caret if there is one, else the one just after it. Null when neither
 * side is a bracket in code with a partner.
 * @param {string} text
 * @param {number} offset
 * @returns {[number, number] | null}
 *
 * @example
 * matchBracket('f(a[1])', 2); // [1, 6]: the caret is just after `(`
 * matchBracket('s := "(";', 7); // null: the bracket is in a string
 */
export function matchBracket(text, offset) {
  if (!last || last.text !== text) last = { text, pairs: bracketPairs(text) };
  const pairs = last.pairs;
  for (const at of [offset - 1, offset]) {
    const partner = pairs.get(at);
    if (partner !== undefined && partner >= 0) return [at, partner];
  }
  return null;
}

/** The offset of the line break that ends the line `at` is on, or the text's end. @param {string} text @param {number} at */
function lineEnd(text, at) {
  const end = text.indexOf('\n', at);
  return end < 0 ? text.length : end;
}

/** Just past the end of the comment `/*` at `at` starts, nested comments included. @param {string} text @param {number} at */
function commentEnd(text, at) {
  let depth = 0;
  while (at < text.length) {
    if (text[at] === '/' && text[at + 1] === '*') {
      depth++;
      at += 2;
    } else if (text[at] === '*' && text[at + 1] === '/') {
      depth--;
      at += 2;
      if (depth === 0) return at;
    } else {
      at++;
    }
  }
  return at;
}

/** Just past the string `"` at `at` starts, or the end of its line when it is not closed. @param {string} text @param {number} at */
function stringEnd(text, at) {
  for (at++; at < text.length; at++) {
    if (text[at] === '\\') at++;
    else if (text[at] === '"') return at + 1;
    else if (text[at] === '\n') return at;
  }
  return at;
}

/**
 * Just past a here-string whose header follows `#string` at `at`: the content runs from the line
 * after the name to the first line whose first word is the name, which ends it. A header without
 * a name ends at once.
 * @param {string} text @param {number} at
 */
function hereStringEnd(text, at) {
  const header = /^(?:\s*,\s*(?:\w+|\\%))*\s*([A-Za-z_]\w*)/.exec(text.slice(at, at + 200));
  if (!header) return at;
  const name = header[1];
  const close = new RegExp('^[ \\t]*' + name + '(?!\\w)');
  let line = lineEnd(text, at + header[0].length) + 1;
  while (line < text.length) {
    const end = lineEnd(text, line);
    const found = close.exec(text.slice(line, end));
    if (found) return line + found[0].length;
    line = end + 1;
  }
  return text.length;
}
