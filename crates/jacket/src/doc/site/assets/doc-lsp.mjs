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
// The page also carries the names' colours, the inlay hints and the hover text the server gave
// as the site was built, so none of them needs a server until the reader edits. An edit hides the
// hints; the server then colours the edited names.
//
// A block that shows part of a program (lines `from` on) holds the server's messages, hovers and
// names for the whole program, by the program's lines, and shows those of the lines it shows.
//
// All the examples of a page share one session and one file, `main.jai`: the server is told the
// text of the example the reader is working in.

import {
  createServer,
  flagged,
  fromMark,
  HOVER,
  inlayHints,
  hoverTip,
  lineStarts,
  pointAt,
  problemsAt,
  problemsOf,
  placeTip,
  renderTip,
  rolesOf,
  squiggles,
  tokensOf,
} from './editor-lsp.mjs';

const FILE = 'main.jai';

/**
 * What site.js gives this module: the compiler's worker and the page's own helpers.
 * @typedef {{
 *   available: () => Promise<boolean>,
 *   ask: (request: Record<string, unknown>, limit: number) => Promise<{ lsp?: import('./editor-lsp.mjs').LspMessage[] }>,
 *   program: (figure: Element, text: string) => Promise<string>,
 *   hovers: (figure: Element) => Promise<{ texts: string[], at: [number, number, number, number][] } | null>,
 *   shown: (figure: Element) => { text: string, from: number },
 *   recolour: (figure: Element, text: string, roles: Map<string, string>, hints: Map<string, string>) => void,
 *   busy: () => boolean,
 *   highlight: (code: string) => string,
 *   onLost: (listener: () => void) => void,
 * }} Host
 * @typedef {{
 *   figure: Element, ed: HTMLElement, pre: HTMLElement, gut: HTMLElement,
 *   shipped: import('./editor-lsp.mjs').Diagnostic[], diags: import('./editor-lsp.mjs').Diagnostic[],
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

/** The example a figure holds, or null for one with no line numbers. @param {Element} figure */
function exampleOf(figure) {
  const known = examples.get(figure);
  if (known) return known;
  const ed = /** @type {HTMLElement | null} */ (figure.querySelector('.ed.num'));
  const pre = /** @type {HTMLElement | null} */ (ed?.querySelector(':scope > pre.code'));
  const gut = /** @type {HTMLElement | null} */ (ed?.querySelector(':scope > .gut'));
  if (!ed || !pre || !gut || !(gut.firstChild instanceof Text)) return null;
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

/** The text an example shows as built, and the program's line it starts on. @param {Example} e */
const builtOf = (e) => /** @type {Host} */ (host).shown(e.figure);

/** The text an example shows now. @param {Example} e */
const textOf = (e) => (e.area ? e.area.value : builtOf(e).text);

/** Whether an example shows its text as built: the server's names and hints are for it. @param {Example} e */
const pristine = (e) => textOf(e) === builtOf(e).text;

/**
 * The messages of the lines an example shows, by those lines: the server's are by the program's.
 * A message stays while it or one of its notes is on a shown line; its places keep the program's
 * line in their `at`.
 * @param {Example} e @param {string} text
 */
function shownDiags(e, text) {
  const from = builtOf(e).from;
  if (!from) return e.diags;
  const count = text.split('\n').length;
  /** @template {{ line: number, end?: { line: number, column: number } }} P @param {P} p @returns {P} */
  const moved = (p) => ({
    ...p,
    line: p.line - from,
    end: p.end && { line: p.end.line - from, column: p.end.column },
  });
  /** @param {{ file: string, line: number }} p */
  const shown = (p) => p.file === FILE && p.line > from && p.line <= from + count;
  return e.diags.flatMap((d) =>
    shown(d) || d.notes?.some(shown)
      ? [{ ...moved(d), ...(d.notes ? { notes: d.notes.map(moved) } : {}) }]
      : [],
  );
}

/**
 * Where a message's places lead in an example: a place on one of its shown lines selects it.
 * @param {Example} e
 * @returns {import('./editor-lsp.mjs').Go}
 */
function goIn(e) {
  return {
    can: (place) =>
      !!e.area &&
      place.file === FILE &&
      place.line >= 1 &&
      // A final newline ends the last line; it does not start another.
      place.line <= textOf(e).replace(/\n$/, '').split('\n').length,
    to(place) {
      const area = e.area;
      if (!area) return;
      const starts = lineStarts(area.value);
      const at = starts[place.line - 1] + place.column - 1;
      hideTip();
      area.focus({ preventScroll: true });
      area.setSelectionRange(at, at);
      const spot = window.jacketLayout.spot(e.pre, at);
      if (spot.top < 0 || spot.top + spot.height > innerHeight)
        scrollBy({ top: spot.top - innerHeight / 3, behavior: 'smooth' });
    },
  };
}

/** Draws the example's numbers, icons and underlines from its messages. @param {Example} e */
function draw(e) {
  const text = textOf(e);
  const diags = shownDiags(e, text);
  window.jacketNumbers(e.figure);
  for (const old of e.gut.querySelectorAll('.dg-flag')) old.remove();
  const starts = lineStarts(text);
  // Each icon sits beside the first row of its line, in the numbers' frame.
  const gut = e.gut.getBoundingClientRect();
  for (const [line, severity] of flagged(diags, FILE)) {
    const spot = window.jacketLayout.spot(e.pre, starts[line - 1] ?? text.length);
    const flag = document.createElement('div');
    flag.className = 'dg-flag dg-' + severity;
    flag.style.top = spot.top - gut.top - e.gut.clientTop + 'px';
    flag.style.height = spot.height + 'px';
    e.gut.append(flag);
  }
  if (!e.layer && !diags.length) return;
  if (!e.layer) {
    const marks = document.createElement('div');
    marks.className = 'dg-marks';
    marks.setAttribute('aria-hidden', 'true');
    e.layer = marks.appendChild(document.createElement('div'));
    e.ed.append(marks);
  }
  squiggles(e.layer, { diags, file: FILE, text, of: e.pre });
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
      e.diags = problemsOf(FILE, found, running.root);
      draw(e);
    }
    // The names of edited text take the server's colours, and its inlay hints come back.
    if (found && !pristine(e) && textOf(e) === text) {
      const from = builtOf(e).from;
      const count = text.split('\n').length;
      /** @type {Map<string, string>} */
      const roles = new Map();
      for (const [line, character, , role] of rolesOf(await tokensOf(running, FILE)))
        if (line >= from && line < from + count) roles.set(line - from + ':' + character, role);
      /** @type {Map<string, string>} */
      const hints = new Map();
      for (const [line, character, label] of await inlayHints(running, FILE, from, from + count))
        if (line >= from && line < from + count) hints.set(line - from + ':' + character, label);
      if (textOf(e) === text) {
        host.recolour(e.figure, text, roles, hints);
        draw(e);
      }
    }
    return running;
  } catch {
    broken = true;
    return null;
  }
}

/**
 * The hover text for a position of the example (from zero, by the lines it shows), or null: what
 * the page carries while the text is as built, else the server's.
 * @param {Example} e @param {number} row @param {number} column
 */
async function hover(e, row, column) {
  const line = row + builtOf(e).from;
  if (pristine(e)) {
    const known = await /** @type {Host} */ (host).hovers(e.figure);
    if (known) {
      const hit = known.at.find(([l, c, n]) => l === line && column >= c && column < c + n);
      return hit ? (known.texts[hit[3]] ?? null) : null;
    }
  }
  return later(async () => {
    const running = await tell(e);
    if (!running) return null;
    try {
      return await running.hover(running.uriOf(FILE), line, column);
    } catch {
      return null;
    }
  });
}

/** One popover for the page, made when first needed. @type {{ el: HTMLElement, tip: ReturnType<typeof hoverTip> } | null} */
let popup = null;

function hideTip() {
  popup?.tip.hide();
}

function popover() {
  if (popup) return popup;
  const el = document.createElement('div');
  el.className = 'dg-tip';
  el.setAttribute('role', 'tooltip');
  el.hidden = true;
  document.body.append(el);
  popup = { el, tip: hoverTip(el) };
  window.addEventListener('scroll', hideTip, { passive: true });
  document.addEventListener('keydown', hideTip);
  return popup;
}

/**
 * Makes the example's editor show and use the language server's messages. Returns what the
 * editor calls when its text changes, or null for an example with no line numbers.
 * @param {Element} figure @param {HTMLTextAreaElement} area
 * @returns {{ edited: () => void, reframed: () => void } | null}
 */
export function attach(figure, area) {
  const e = exampleOf(figure);
  if (!e || !host) return null;
  e.area = area;
  const highlight = host.highlight;
  /** The name under the pointer, as `row:from`; '' off the text. */
  let pointed = '';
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
    const text = area.value;
    // Leaving the name the popover is about closes it soon, whatever the server is doing.
    const at = pointAt(e.pre, text, x, y);
    pointed = at ? `${at.row}:${at.from}` : '';
    popup?.tip.at(pointed);
    if (!at || (popup && pointed === popup.tip.about)) return;
    const key = pointed;
    dwell = setTimeout(async () => {
      const { el, tip } = popover();
      /** @param {import('./editor-lsp.mjs').Pointed[]} problems @param {string} types */
      const show = (problems, types) => {
        renderTip(el, types, highlight, problems, goIn(e));
        tip.show(key);
        el.style.maxHeight = '';
        const place = placeTip(
          { x, y },
          { width: el.offsetWidth, height: el.offsetHeight },
          { left: 0, top: 0, right: innerWidth, bottom: innerHeight },
        );
        el.style.maxHeight = place.maxHeight + 'px';
        el.style.left = place.left + 'px';
        el.style.top = place.top + 'px';
      };
      const problems = () =>
        problemsAt(shownDiags(e, text), FILE, text.split('\n'), at.row, at.column);
      // What the page already knows shows at once; the server's types join it when they come.
      if (problems().length) show(problems(), '');
      const types = await hover(e, at.row, at.column);
      // An answer for a name the pointer has left, or for other text, is dropped.
      if (pointed !== key || area.value !== text) return;
      if (problems().length || types) show(problems(), types ?? '');
    }, HOVER.rest);
  });
  area.addEventListener('mouseleave', () => {
    clearTimeout(dwell);
    pointed = '';
    popup?.tip.leave();
  });
  const edited = () => {
    hideTip();
    // The messages were for other text: the ones the page carried return when the text does.
    if (pristine(e)) {
      e.diags = e.shipped;
      draw(e);
      clearTimeout(e.syncing);
      return;
    }
    e.diags = [];
    draw(e);
    clearTimeout(e.syncing);
    e.syncing = setTimeout(function again() {
      if (host?.busy()) {
        e.syncing = setTimeout(again, 1000);
        return;
      }
      void later(() => tell(e));
    }, 400);
  };
  // Showing more of the program leaves the program as it was, so its messages stand: the server
  // would not send them again. They are drawn again over the lines shown now.
  const reframed = () => {
    hideTip();
    draw(e);
  };
  return { edited, reframed };
}
