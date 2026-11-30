// @ts-check
// The language server's messages in the editable examples of the docs: a wavy line under the
// text, an icon beside the line number, and the hover popover with the types the server knows.
//
// A page carries what the server says about each example as it was built (`data-marks`, found by
// `jacket doc` with the same editor-lsp.mjs), so `mark` draws it as soon as the page loads, with
// no server. The server itself starts only when a reader edits an example or rests the pointer
// on a name in it; from then on it answers for that example and its messages replace the ones
// the page carried (for the text as it was built they are the same).
//
// All the examples of a page share one session and one file, `main.jai`: the server is told the
// text of the example the reader is working in.

import {
  createServer,
  flagged,
  fromLsp,
  fromMark,
  messagesAt,
  metrics,
  pointAt,
  renderTip,
  squiggles,
} from './editor-lsp.mjs';

const FILE = 'main.jai';

/**
 * What site.js gives this module: the compiler's worker and the page's own helpers.
 * @typedef {{
 *   available: () => Promise<boolean>,
 *   ask: (request: Record<string, unknown>, limit: number) => Promise<{ lsp?: import('./editor-lsp.mjs').LspMessage[] }>,
 *   program: (figure: Element, text: string) => Promise<string>,
 *   busy: () => boolean,
 *   highlight: (code: string) => string,
 *   onLost: (listener: () => void) => void,
 * }} Host
 * @typedef {{
 *   figure: Element, ed: HTMLElement, pre: HTMLElement, gut: HTMLElement, number: Text,
 *   original: string, shipped: import('./editor-lsp.mjs').Diagnostic[], diags: import('./editor-lsp.mjs').Diagnostic[],
 *   area: HTMLTextAreaElement | null, layer: HTMLElement | null, syncing?: number,
 * }} Example
 */

/** @type {Host | null} */
let host = null;
/** @type {ReturnType<typeof createServer> | null} */
let server = null;
/** Whether the server could not be reached, so the page stops asking. */
let broken = false;
/** Work for the server, one piece at a time. @type {Promise<unknown>} */
let queue = Promise.resolve();
/** @type {WeakMap<Element, Example>} */
const examples = new WeakMap();

/** Gives the module the page's compiler worker and helpers; once per page load. @param {Host} given */
export function setup(given) {
  if (host) return;
  host = given;
  host.onLost(() => server?.reset());
}

/** @param {number} count */
const numbers = (count) => Array.from({ length: count }, (_, n) => n + 1).join('\n');

/**
 * The example a figure holds, or null for one with no line numbers. `original` is its text as
 * built, for a reader's edit may already have changed what the page shows.
 * @param {Element} figure @param {string} [original]
 */
function exampleOf(figure, original) {
  const known = examples.get(figure);
  if (known) return known;
  const ed = /** @type {HTMLElement | null} */ (figure.querySelector('.ed.num'));
  const pre = /** @type {HTMLElement | null} */ (ed?.querySelector(':scope > pre.code'));
  const gut = /** @type {HTMLElement | null} */ (ed?.querySelector(':scope > .gut'));
  const number = gut?.firstChild;
  if (!ed || !pre || !gut || !(number instanceof Text)) return null;
  /** @type {import('./editor-lsp.mjs').Mark[]} */
  let shipped = [];
  try {
    shipped = JSON.parse(figure.getAttribute('data-marks') ?? '[]');
  } catch {
    // The page's own copy of the messages is unreadable: the server will give them.
  }
  const diags = shipped.map((m) => fromMark(FILE, m));
  /** @type {Example} */
  const example = {
    figure,
    ed,
    pre,
    gut,
    number,
    original: original ?? pre.textContent ?? '',
    shipped: diags,
    diags,
    area: null,
    layer: null,
  };
  examples.set(figure, example);
  watch.observe(pre);
  return example;
}

/** Lays an example's marks out again when its code's box changes: a narrower page pads it differently. */
const watch = new ResizeObserver((entries) => {
  for (const entry of entries) {
    const figure = entry.target.closest('figure.ex');
    const e = figure && examples.get(figure);
    if (e) draw(e);
  }
});

/** The text an example shows now. @param {Example} e */
const textOf = (e) => (e.area ? e.area.value : e.original);

/** Draws the example's numbers, icons and underlines from its messages. @param {Example} e */
function draw(e) {
  const text = textOf(e);
  const lines = text.split('\n').length;
  if (e.number.data !== numbers(lines)) e.number.data = numbers(lines);
  for (const old of e.gut.querySelectorAll('.dg-flag')) old.remove();
  const m = metrics(getComputedStyle(e.pre));
  for (const [line, severity] of flagged(e.diags, FILE)) {
    const flag = document.createElement('div');
    flag.className = 'dg-flag dg-' + severity;
    flag.style.top = m.top + (line - 1) * m.height + 'px';
    flag.style.height = m.height + 'px';
    e.gut.append(flag);
  }
  if (!e.layer && !e.diags.length) return;
  if (!e.layer) {
    const marks = document.createElement('div');
    marks.className = 'dg-marks';
    marks.setAttribute('aria-hidden', 'true');
    e.layer = marks.appendChild(document.createElement('div'));
    e.ed.append(marks);
  }
  squiggles(e.layer, { diags: e.diags, file: FILE, text, of: e.pre });
}

/** Draws what the page carries about each example of the page; no server. @param {ParentNode} root */
export function mark(root) {
  for (const figure of root.querySelectorAll('figure.ex[data-marks]')) {
    const e = exampleOf(figure);
    if (e) draw(e);
  }
  // The text is laid out again once the page's fonts are in.
  document.fonts?.ready.then(() => {
    for (const figure of root.querySelectorAll('figure.ex[data-marks]')) {
      const e = exampleOf(figure);
      if (e) draw(e);
    }
  });
}

/** Runs `work` after the work before it. @template T @param {() => Promise<T>} work @returns {Promise<T>} */
function later(work) {
  const next = queue.then(work, work);
  queue = next.catch(() => {});
  return next;
}

/** The session with the server, made when first needed. */
function session() {
  const given = /** @type {Host} */ (host);
  server ??= createServer(
    async (messages) => (await given.ask({ lsp: messages }, 30_000)).lsp ?? [],
  );
  return server;
}

/**
 * Tells the server the example's text, starting the server if it is not running, and takes what
 * it reports. Null when there is no server to ask.
 * @param {Example} e
 */
async function tell(e) {
  if (broken || !host || host.busy()) return null;
  try {
    if (!(await host.available())) return null;
    const text = textOf(e);
    const program = await host.program(e.figure, text);
    const running = session();
    const found = running.published(await running.sync({ [FILE]: program }))[FILE];
    if (found && textOf(e) === text) {
      e.diags = found.map((d) => fromLsp(FILE, d));
      draw(e);
    }
    return running;
  } catch {
    broken = true;
    return null;
  }
}

/** The hover text for a position of the example, or null. @param {Example} e @param {number} row @param {number} column */
function hover(e, row, column) {
  return later(async () => {
    const running = await tell(e);
    if (!running) return null;
    try {
      return await running.hover(running.uriOf(FILE), row, column);
    } catch {
      return null;
    }
  });
}

/** One popover for the page. @type {HTMLElement | null} */
let tip = null;
/** @type {number | undefined} */
let leaving;

function hideTip() {
  clearTimeout(leaving);
  if (tip) tip.hidden = true;
}

/** @returns {HTMLElement} */
function popover() {
  if (tip) return tip;
  tip = document.createElement('div');
  tip.className = 'dg-tip';
  tip.setAttribute('role', 'tooltip');
  tip.hidden = true;
  tip.addEventListener('mouseenter', () => clearTimeout(leaving));
  tip.addEventListener('mouseleave', hideTip);
  document.body.append(tip);
  window.addEventListener('scroll', hideTip, { passive: true });
  document.addEventListener('keydown', hideTip);
  return tip;
}

/**
 * Makes the example's editor show and use the language server's messages. Returns what the
 * editor calls when its text changes, or null for an example with no line numbers.
 * @param {Element} figure @param {HTMLTextAreaElement} area @param {string} original the text as built
 * @returns {{ edited: () => void } | null}
 */
export function attach(figure, area, original) {
  const e = exampleOf(figure, original);
  if (!e || !host) return null;
  e.area = area;
  const highlight = host.highlight;
  /** The place the popover was last asked for, as `row:column`. */
  let asked = '';
  /** @type {number | undefined} */
  let dwell;
  area.addEventListener('scroll', () => {
    if (e.layer)
      e.layer.style.transform = `translate(${-e.pre.scrollLeft}px, ${-e.pre.scrollTop}px)`;
    hideTip();
  });
  area.addEventListener('mousemove', (event) => {
    clearTimeout(dwell);
    const { clientX: x, clientY: y } = event;
    dwell = setTimeout(async () => {
      const text = area.value;
      const at = pointAt(e.pre, text, x, y);
      if (!at) {
        asked = '';
        return hideTip();
      }
      const key = `${at.row}:${at.from}`;
      if (tip && !tip.hidden && key === asked) return;
      asked = key;
      const el = popover();
      /** @param {string[]} parts */
      const show = (parts) => {
        renderTip(el, parts.join('\n\n'), highlight);
        el.hidden = false;
        const above = y - el.offsetHeight - 12;
        el.style.left = Math.max(8, Math.min(x, innerWidth - el.offsetWidth - 8)) + 'px';
        el.style.top = (above > 4 ? above : y + 18) + 'px';
      };
      const notes = () => messagesAt(e.diags, FILE, text.split('\n'), at.row, at.column);
      // What the page already knows shows at once; the server's types join it when they come.
      if (notes().length) show(notes());
      else hideTip();
      const types = await hover(e, at.row, at.column);
      if (asked !== key || area.value !== text) return;
      const parts = [...notes(), ...(types ? [types] : [])];
      if (parts.length) show(parts);
      else hideTip();
    }, 350);
  });
  area.addEventListener('mouseleave', () => {
    clearTimeout(dwell);
    asked = '';
    leaving = setTimeout(hideTip, 250);
  });
  area.addEventListener('mouseenter', () => clearTimeout(leaving));
  return {
    edited() {
      hideTip();
      // The messages were for other text: the ones the page carried return when the text does.
      e.diags = textOf(e) === e.original ? e.shipped : [];
      draw(e);
      clearTimeout(e.syncing);
      e.syncing = setTimeout(function again() {
        if (host?.busy()) {
          e.syncing = setTimeout(again, 1000);
          return;
        }
        void later(() => tell(e));
      }, 400);
    },
  };
}
