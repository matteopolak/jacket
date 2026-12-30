// @ts-check
// What every editor of the site shares about the language server: the playground's and the
// book's. Messages in and out of the server, the diagnostics they carry and how they are drawn,
// and the hover popover. `jacket doc` loads this same file under Node (example_check.rs) to find
// each example's messages while it builds the site, so a page can show them before any server
// has started and they are the ones the server will give.
//
// Nothing here touches the page when it is loaded; the functions that draw take their elements.

/** The folder the editors' files live in, as the server sees them. */
export const ROOT = 'file:///workspace/';

/**
 * @typedef {{ file: string, line: number, column: number, end: { line: number, column: number }, message: string, at: string }} Note
 * A place a message's note points to, from 1, and where it is as the reader reads it (`at`,
 * `file:line:column`, which stays the program's own when an editor shows part of the program).
 * @typedef {{ severity: string, file: string, line: number, column: number, message: string, end?: { line: number, column: number }, at?: string, notes?: Note[], raw?: any }} Diagnostic
 * @typedef {{ id?: number, method?: string, result?: any, error?: unknown, params?: any }} LspMessage
 * @typedef {{ start: { line: number, character: number }, end: { line: number, character: number } }} Range
 * @typedef {{ location: { uri: string, range: Range }, message: string }} Related
 * @typedef {{ range: Range, severity?: number, message: string, relatedInformation?: Related[], data?: any }} LspDiagnostic
 * One message of the server about a program, as a page carries it: where it starts (line,
 * character) and ends, its severity (1 error to 4 hint), its text, and its notes with a place
 * (left out when it has none). Positions are the server's own, from zero.
 * @typedef {[number, number, number, number, number, string] | [number, number, number, number, number, string, NoteMark[]]} Mark
 * A note of a mark: where it starts and ends, its text, and the file it is in.
 * @typedef {[number, number, number, number, string, string]} NoteMark
 */

const SEVERITIES = ['error', 'error', 'warning', 'information', 'hint'];
/** Worst first. */
const RANK = ['hint', 'information', 'warning', 'error'];

/**
 * The name of a file the server names by `uri`: its path below `root` for a file of the
 * editors, else the file's own name.
 * @param {string} uri @param {string} [root]
 */
export function nameOf(uri, root = ROOT) {
  const path = uri.startsWith(root) ? uri.slice(root.length) : uri.slice(uri.lastIndexOf('/') + 1);
  try {
    return decodeURIComponent(path);
  } catch {
    return path;
  }
}

/**
 * Whether the server's message only marks the place of another message's note (`data.related`):
 * the editors draw a note from the message it belongs to.
 * @param {LspDiagnostic} d
 */
export const marksNote = (d) => d.data?.related === true;

/** @param {string} file @param {Range} range @param {string} message @returns {Note} */
function noteOf(file, range, message) {
  const line = range.start.line + 1;
  const column = range.start.character + 1;
  return {
    file,
    line,
    column,
    end: { line: range.end.line + 1, column: range.end.character + 1 },
    message,
    at: `${file}:${line}:${column}`,
  };
}

/**
 * A message of the server as the editors hold it: from 1, with the severity as a word and the
 * notes that have a place.
 * @param {string} file @param {LspDiagnostic} d @param {string} [root] @returns {Diagnostic}
 */
export function fromLsp(file, d, root = ROOT) {
  const line = d.range.start.line + 1;
  const column = d.range.start.character + 1;
  /** @type {Diagnostic} */
  const found = {
    severity: SEVERITIES[d.severity ?? 1] ?? 'error',
    file,
    line,
    column,
    message: d.message,
    end: { line: d.range.end.line + 1, column: d.range.end.character + 1 },
    at: `${file}:${line}:${column}`,
  };
  const notes = (d.relatedInformation ?? []).map((r) =>
    noteOf(nameOf(r.location.uri, root), r.location.range, r.message),
  );
  if (notes.length) found.notes = notes;
  return found;
}

/**
 * The server's messages about `file` as the editors hold them, without the hints that only mark
 * a note's place.
 * @example problemsOf('main.jai', published['main.jai'])
 * @param {string} file @param {LspDiagnostic[]} list @param {string} [root]
 */
export function problemsOf(file, list, root = ROOT) {
  return list.filter((d) => !marksNote(d)).map((d) => fromLsp(file, d, root));
}

/** What a page carries of a message of the server. @param {LspDiagnostic} d @param {string} [root] @returns {Mark} */
export function compact(d, root = ROOT) {
  const { start, end } = d.range;
  /** @type {[number, number, number, number, number, string]} */
  const mark = [start.line, start.character, end.line, end.character, d.severity ?? 1, d.message];
  const notes = (d.relatedInformation ?? []).map(
    ({ location: { uri, range }, message }) =>
      /** @type {NoteMark} */ ([
        range.start.line,
        range.start.character,
        range.end.line,
        range.end.character,
        message,
        nameOf(uri, root),
      ]),
  );
  return notes.length ? [...mark, notes] : mark;
}

/** @param {number} line @param {number} character @param {number} endLine @param {number} endCharacter @returns {Range} */
const rangeOf = (line, character, endLine, endCharacter) => ({
  start: { line, character },
  end: { line: endLine, character: endCharacter },
});

/** The message a page's mark stands for, as `fromLsp` makes it from the server's own. @param {string} file @param {Mark} mark */
export function fromMark(file, [line, character, endLine, endCharacter, severity, message, notes]) {
  /** @type {LspDiagnostic} */
  const d = { range: rangeOf(line, character, endLine, endCharacter), severity, message };
  if (notes?.length)
    d.relatedInformation = notes.map(([l, c, el, ec, text, name]) => ({
      location: { uri: ROOT + name, range: rangeOf(l, c, el, ec) },
      message: text,
    }));
  return fromLsp(file, d);
}

// The server ---------------------------------------------------------------------------------

/**
 * A language-server session over `send`, which takes messages for the server and answers with
 * the messages it sent back. The session starts it on first use and tells it of the files that
 * changed.
 * @param {(messages: Record<string, unknown>[]) => Promise<LspMessage[]>} send
 * @param {string} [root]
 */
export function createServer(send, root = ROOT) {
  let ready = false;
  let next = 100;
  /** The version of each file the server has, and the text it was sent. @type {Map<string, { version: number, text: string }>} */
  const served = new Map();
  /** Library files the server has been given to read. @type {Set<string>} */
  const opened = new Set();
  /** @param {string} name */
  const uriOf = (name) => root + name;

  async function start() {
    const started = await send([
      {
        jsonrpc: '2.0',
        id: 1,
        method: 'initialize',
        params: {
          processId: null,
          rootUri: root,
          capabilities: { textDocument: { hover: { contentFormat: ['markdown', 'plaintext'] } } },
        },
      },
      { jsonrpc: '2.0', method: 'initialized', params: {} },
    ]);
    const answer = started.find((m) => m.id === 1 && m.result);
    if (!answer) return false;
    legend = answer.result.capabilities?.semanticTokensProvider?.legend?.tokenTypes ?? [];
    ready = true;
    served.clear();
    opened.clear();
    return true;
  }

  /** The names of the server's semantic token types, by index. @type {string[]} */
  let legend = [];

  return {
    uriOf,
    /** The folder the files live in, as the server sees them. */
    root,
    opened,
    /** Whether the server has started. */
    get ready() {
      return ready;
    },
    /** The server's semantic token types, by the index its tokens use. */
    get legend() {
      return legend;
    },
    /** Forgets the server, because the worker it ran in is gone. */
    reset() {
      ready = false;
      served.clear();
      opened.clear();
    },
    /** Whether the server has `text` as the file `name`. @param {string} name @param {string} text */
    has(name, text) {
      return served.get(name)?.text === text;
    },
    /**
     * Makes the server's copy of the files `files` (a name and its text each), starting the
     * server if it has not, and returns what it said back.
     * @param {Record<string, string>} files
     */
    async sync(files) {
      if (!ready && !(await start())) return [];
      /** @type {Record<string, unknown>[]} */
      const out = [];
      for (const name of served.keys()) {
        if (name in files) continue;
        out.push({
          jsonrpc: '2.0',
          method: 'textDocument/didClose',
          params: { textDocument: { uri: uriOf(name) } },
        });
        served.delete(name);
      }
      for (const [name, text] of Object.entries(files)) {
        const had = served.get(name);
        if (had && had.text === text) continue;
        const version = (had?.version ?? 0) + 1;
        served.set(name, { version, text });
        out.push(
          had
            ? {
                jsonrpc: '2.0',
                method: 'textDocument/didChange',
                params: {
                  textDocument: { uri: uriOf(name), version },
                  contentChanges: [{ text }],
                },
              }
            : {
                jsonrpc: '2.0',
                method: 'textDocument/didOpen',
                params: { textDocument: { uri: uriOf(name), languageId: 'jai', version, text } },
              },
        );
      }
      return out.length ? send(out) : [];
    },
    /** Gives the server a library file to read, once. @param {string} uri @param {string} text */
    async open(uri, text) {
      if (opened.has(uri)) return;
      opened.add(uri);
      try {
        await send([
          {
            jsonrpc: '2.0',
            method: 'textDocument/didOpen',
            params: { textDocument: { uri, languageId: 'jai', version: 1, text } },
          },
        ]);
      } catch (error) {
        opened.delete(uri);
        throw error;
      }
    },
    /** The answer to a request, or undefined. @param {string} method @param {unknown} params */
    async request(method, params) {
      const id = ++next;
      const answer = await send([{ jsonrpc: '2.0', id, method, params }]);
      return answer.find((m) => m.id === id)?.result;
    },
    /**
     * The messages about each file that `messages` published for the text the server has now
     * (a late answer about older text is left out).
     * @param {LspMessage[]} messages
     * @returns {Record<string, LspDiagnostic[]>}
     */
    published(messages) {
      /** @type {Record<string, LspDiagnostic[]>} */
      const found = {};
      for (const m of messages) {
        if (m.method !== 'textDocument/publishDiagnostics' || !m.params) continue;
        const name = String(m.params.uri).replace(root, '');
        const sent = served.get(name);
        if (!sent || (m.params.version !== undefined && m.params.version !== sent.version))
          continue;
        found[name] = m.params.diagnostics;
      }
      return found;
    },
    /** The hover text at a position of a file the server has, or null. @param {string} uri @param {number} row @param {number} column */
    async hover(uri, row, column) {
      const result = await this.request('textDocument/hover', {
        textDocument: { uri },
        position: { line: row, character: column },
      });
      const contents = result?.contents;
      if (!contents) return null;
      const value = typeof contents === 'string' ? contents : (contents.value ?? '');
      return String(value).trim() || null;
    },
  };
}

/**
 * What the server says about the program `text`, as marks: what the site build stores in a page.
 * @param {ReturnType<typeof createServer>} server
 * @param {string} text
 * @returns {Promise<Mark[]>}
 */
export async function marksOf(server, text) {
  const file = 'main.jai';
  const found = server.published(await server.sync({ [file]: text }));
  return (found[file] ?? []).filter((d) => !marksNote(d)).map((d) => compact(d, server.root));
}

/**
 * The highlighter's class for each semantic token type a name can have: the classes of
 * `highlight.rs` and `site.js` (`v` a variable or parameter, `f` a procedure, `t` a type, `p` a
 * field, `e` an enum member, `m` a module, `d` a directive, `a` a note). `semantic.rs` gives the
 * names of blocks the build does not run the same classes.
 * @type {Record<string, string>}
 */
export const ROLES = {
  variable: 'v',
  parameter: 'v',
  function: 'f',
  type: 't',
  typeParameter: 't',
  property: 'p',
  enumMember: 'e',
  namespace: 'm',
  macro: 'd',
  decorator: 'a',
};

/** Token types that are never asked about on hover: they are punctuation and literals. */
const NO_HOVER = new Set(['operator', 'keyword', 'number', 'string', 'formatSpecifier']);

/**
 * The semantic tokens of the file `name`, decoded: line, character, length and type name.
 * @param {ReturnType<typeof createServer>} server @param {string} name
 * @returns {Promise<[number, number, number, string][]>}
 */
export async function tokensOf(server, name) {
  const result = await server.request('textDocument/semanticTokens/full', {
    textDocument: { uri: server.uriOf(name) },
  });
  const data = result?.data ?? [];
  /** @type {[number, number, number, string][]} */
  const out = [];
  let line = 0;
  let character = 0;
  for (let i = 0; i + 4 < data.length; i += 5) {
    line += data[i];
    character = data[i] ? data[i + 1] : character + data[i + 1];
    out.push([line, character, data[i + 2], server.legend[data[i + 3]] ?? '']);
  }
  return out;
}

/**
 * The names of a program the highlighter colours by what the server knows of them, as
 * `[line, character, length, class]` (see `ROLES`).
 * @param {[number, number, number, string][]} tokens
 * @returns {[number, number, number, string][]}
 */
export function rolesOf(tokens) {
  return tokens.flatMap(([line, character, length, type]) =>
    ROLES[type]
      ? [/** @type {[number, number, number, string]} */ ([line, character, length, ROLES[type]])]
      : [],
  );
}

/**
 * Everything a page shows of the language server about the program `text` before any server
 * starts in it: its messages (`marks`), inlay hints as `[line, character, label]`, the class of
 * each name (`roles`), and the hover text of each name, each text once (`hovers.texts`) with the
 * places it is for as `[line, character, length, index]`. This is what the site build stores.
 * @param {ReturnType<typeof createServer>} server
 * @param {string} text
 */
export async function factsOf(server, text) {
  const file = 'main.jai';
  const marks = await marksOf(server, text);
  const uri = server.uriOf(file);
  const hints = await inlayHints(server, file, 0, text.split('\n').length);
  const tokens = await tokensOf(server, file);
  /** @type {string[]} */
  const texts = [];
  /** @type {Map<string, number>} */
  const index = new Map();
  /** @type {[number, number, number, number][]} */
  const at = [];
  for (const [line, character, length, type] of tokens) {
    if (NO_HOVER.has(type)) continue;
    const hover = await server.hover(uri, line, character);
    if (!hover) continue;
    let n = index.get(hover);
    if (n === undefined) {
      n = texts.push(hover) - 1;
      index.set(hover, n);
    }
    at.push([line, character, length, n]);
  }
  return { marks, hints, roles: rolesOf(tokens), hovers: { texts, at } };
}

/**
 * The inlay hints of the file `name` on lines `from` to `to` (not included), as
 * `[line, character, label]` with the label's padding spelled out.
 * @param {ReturnType<typeof createServer>} server @param {string} name @param {number} from @param {number} to
 * @returns {Promise<[number, number, string][]>}
 */
export async function inlayHints(server, name, from, to) {
  /** @type {{ position: { line: number, character: number }, label: string | { value: string }[], paddingLeft?: boolean, paddingRight?: boolean }[]} */
  const found =
    (await server.request('textDocument/inlayHint', {
      textDocument: { uri: server.uriOf(name) },
      range: { start: { line: from, character: 0 }, end: { line: to, character: 0 } },
    })) ?? [];
  return found.map((h) => {
    const label = typeof h.label === 'string' ? h.label : h.label.map((p) => p.value).join('');
    return [
      h.position.line,
      h.position.character,
      (h.paddingLeft ? ' ' : '') + label + (h.paddingRight ? ' ' : ''),
    ];
  });
}

// The marks ----------------------------------------------------------------------------------

/** The most serious message on each line (from 1), hints aside. @param {Diagnostic[]} diags @param {string} file @returns {Map<number, string>} */
export function flagged(diags, file) {
  /** @type {Map<number, string>} */
  const lines = new Map();
  for (const d of diags) {
    if (d.file !== file || d.line < 1 || d.severity === 'hint') continue;
    const had = lines.get(d.line);
    if (!had || RANK.indexOf(d.severity) > RANK.indexOf(had)) lines.set(d.line, d.severity);
  }
  return lines;
}

/**
 * The columns a message (or a note) covers on its first line: its range, or the name at its start.
 * @param {{ line: number, column: number, end?: { line: number, column: number } }} d
 * @param {string} text that line's text
 */
export function covered(d, text) {
  const from = Math.max(d.column - 1, 0);
  let to = from;
  if (d.end && d.end.line === d.line) to = d.end.column - 1;
  else if (d.end) to = text.length;
  else while (to < text.length && /[A-Za-z0-9_]/.test(text[to])) to++;
  return { from, to };
}

/**
 * A message the pointer is on, and which of its parts: `part` is -1 for the message's own place
 * and otherwise the index of the note.
 * @typedef {{ d: Diagnostic, part: number }} Pointed
 */

/**
 * The messages at a position (from zero) of `file`: each one whose place or one of whose notes'
 * places covers it, once.
 * @param {Diagnostic[]} diags @param {string} file @param {string[]} lines @param {number} row @param {number} column
 * @returns {Pointed[]}
 */
export function problemsAt(diags, file, lines, row, column) {
  /** @param {{ file: string, line: number, column: number, end?: { line: number, column: number } }} p */
  const on = (p) => {
    if (p.file !== file || p.line !== row + 1) return false;
    const { from, to } = covered(p, lines[row] ?? '');
    return column >= from && column < Math.max(to, from + 1);
  };
  /** @type {Pointed[]} */
  const found = [];
  for (const d of diags) {
    if (on(d)) found.push({ d, part: -1 });
    else {
      const part = (d.notes ?? []).findIndex(on);
      if (part >= 0) found.push({ d, part });
    }
  }
  return found;
}

/** @type {CanvasRenderingContext2D | null | undefined} */
let canvas;

/**
 * The width of one character of a code block's monospaced text.
 * @param {HTMLElement} of the element the text is laid out in
 */
function cellWidth(of) {
  const style = getComputedStyle(of);
  if (canvas === undefined) canvas = document.createElement('canvas').getContext('2d');
  if (!canvas) return (parseFloat(style.fontSize) || 13) * 0.6;
  canvas.font = `${style.fontSize} ${style.fontFamily}`;
  return canvas.measureText('0000000000').width / 10;
}

/** The offset in `text` where each of its lines starts. @param {string} text */
export function lineStarts(text) {
  const starts = [0];
  for (let i = 0; i < text.length; i++) if (text[i] === '\n') starts.push(i + 1);
  return starts;
}

/**
 * Underlines each message's text with a wavy line, coloured by how serious it is, and the text
 * each of its notes points to in the notes' colour: one line per row the text is drawn on, so
 * text that wraps is underlined on each of its rows. `into` is the layer over the text, moved by
 * the scroll of `of`, the element the text is laid out in.
 * @param {HTMLElement} into
 * @param {{ diags: Diagnostic[], file: string, text: string, of: HTMLElement }} shown
 */
export function squiggles(into, { diags, file, text, of }) {
  into.textContent = '';
  const layout = window.jacketLayout;
  const starts = lineStarts(text);
  // Where `into` sits with no scroll: its frame, the layer it moves in.
  const frame = (into.parentElement ?? of).getBoundingClientRect();
  const left = frame.left - of.scrollLeft;
  const top = frame.top - of.scrollTop;
  /** @param {{ file: string, line: number, column: number, end?: { line: number, column: number } }} p @param {string} kind */
  const underline = (p, kind) => {
    if (p.file !== file || p.line < 1 || p.line > starts.length) return;
    const at = starts[p.line - 1];
    const line = text.slice(at, (starts[p.line] ?? text.length + 1) - 1);
    const covers = covered(p, line);
    const from = at + Math.min(covers.from, line.length);
    const to = at + Math.min(covers.to, line.length);
    let rows = layout.rows(of, from, to);
    // A message on no text (the end of a line) underlines the place after it.
    if (!rows.length) {
      const spot = layout.spot(of, from);
      rows = [{ ...spot, right: spot.left + cellWidth(of) }];
    }
    for (const row of rows) {
      const el = document.createElement('div');
      el.className = 'dg-sq ' + kind;
      el.style.left = row.left - left + 'px';
      el.style.top = row.top - top + 'px';
      el.style.width = row.right - row.left + 'px';
      el.style.height = row.height + 'px';
      into.append(el);
    }
  };
  for (const d of diags) {
    underline(d, d.severity);
    // A note on the message's own place adds nothing to its underline.
    for (const note of d.notes ?? [])
      if (note.line !== d.line || note.column !== d.column) underline(note, 'note');
  }
  into.style.transform = `translate(${-of.scrollLeft}px, ${-of.scrollTop}px)`;
}

/**
 * The character under a pointer: its row and column from zero, and the columns of the name it is
 * part of (or of itself); null off the text and on an inlay hint.
 * `of` is the element `text` is laid out in.
 * @param {HTMLElement} of @param {string} text @param {number} x @param {number} y
 */
export function pointAt(of, text, x, y) {
  const at = window.jacketLayout.char(of, x, y, text.length);
  if (at < 0 || text[at] === '\n') return null;
  const start = text.lastIndexOf('\n', at - 1) + 1;
  const stop = text.indexOf('\n', at);
  const line = text.slice(start, stop < 0 ? text.length : stop);
  const row = text.slice(0, start).split('\n').length - 1;
  const column = at - start;
  let from = column;
  let to = column + 1;
  if (/[A-Za-z0-9_#]/.test(line[column])) {
    while (from > 0 && /[A-Za-z0-9_#]/.test(line[from - 1])) from--;
    while (to < line.length && /[A-Za-z0-9_]/.test(line[to])) to++;
  }
  return { row, column, from, to };
}

// The popover ---------------------------------------------------------------------------------

/**
 * The hover popover's timing, shared by the book's editors and the playground: how long the
 * pointer rests on a name before the popover is asked for, how long it stays after the pointer
 * leaves the name (unless it moves onto the popover), and how long it takes to fade in or out
 * (`.dg-tip` in site.css uses the same length).
 */
export const HOVER = { rest: 350, linger: 200, fade: 140 };

/**
 * Shows and hides a hover popover: it fades in, stays while the pointer is on the name it is
 * about or on the popover itself, and fades out `HOVER.linger` ms after the pointer leaves both.
 * The close never waits for anything else, such as the server's answer about the name the
 * pointer moved to. Under `prefers-reduced-motion` it appears and goes at once.
 * @param {HTMLElement} tip
 */
export function hoverTip(tip) {
  /** @type {ReturnType<typeof setTimeout> | undefined} */
  let closing;
  /** @type {ReturnType<typeof setTimeout> | undefined} */
  let fading;
  /** The name the popover is about, as its caller keys it. */
  let about = '';
  const stay = () => clearTimeout(closing);
  const shown = () => !tip.hidden && !tip.classList.contains('dg-out');
  function hide() {
    stay();
    about = '';
    if (!shown()) return;
    tip.classList.add('dg-out');
    const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
    fading = setTimeout(
      () => {
        tip.hidden = true;
        tip.classList.remove('dg-out');
      },
      reduced ? 0 : HOVER.fade,
    );
  }
  function leave() {
    stay();
    if (shown()) closing = setTimeout(hide, HOVER.linger);
  }
  tip.addEventListener('mouseenter', stay);
  tip.addEventListener('mouseleave', leave);
  return {
    /** The key of the name the popover is about, or '' while it is closed or closing. */
    get about() {
      return shown() ? about : '';
    },
    /** Opens the popover, or keeps it open, about the name `key`. @param {string} key */
    show(key) {
      stay();
      clearTimeout(fading);
      tip.classList.remove('dg-out');
      about = key;
      tip.hidden = false;
    },
    /**
     * The pointer is over the name `key` ('' for none): the popover stays while it is on the
     * popover's own name and goes soon after it leaves.
     * @param {string} key
     */
    at(key) {
      if (key && key === about) stay();
      else leave();
    },
    leave,
    hide,
  };
}

/** The gap kept between a popover and the edges it must stay inside, and from the pointer. */
const TIP_MARGIN = 8;

/**
 * Where a popover goes so that it stays inside `bounds` (the viewport cut to the editor's scroll
 * container): above the pointer when it fits, else below, else on the roomier side with its
 * height cut to the room (`maxHeight`, for the popover to scroll). It is moved in at the sides.
 * @param {{ x: number, y: number }} pointer @param {{ width: number, height: number }} size
 * @param {{ left: number, top: number, right: number, bottom: number }} bounds
 * @returns {{ left: number, top: number, maxHeight: number }}
 */
export function placeTip(pointer, size, bounds) {
  const above = pointer.y - 12 - bounds.top - TIP_MARGIN;
  const below = bounds.bottom - (pointer.y + 18) - TIP_MARGIN;
  const up = size.height <= above || (size.height > below && above >= below);
  const room = Math.max(0, up ? above : below);
  const height = Math.min(size.height, room);
  const top = up ? pointer.y - 12 - height : pointer.y + 18;
  const far = bounds.right - TIP_MARGIN - size.width;
  const left = Math.max(bounds.left + TIP_MARGIN, Math.min(pointer.x, far));
  return { left, top, maxHeight: room };
}

/** Text with `code` spans as elements. @param {HTMLElement} into @param {string} text @param {(code: string) => string} highlight */
export function inlineCode(into, text, highlight) {
  for (const [n, part] of text.split('`').entries()) {
    if (!part) continue;
    if (n % 2) {
      const code = document.createElement('code');
      code.className = 'dg-c';
      code.innerHTML = highlight(part);
      into.append(code);
    } else into.append(part);
  }
}

/**
 * Where the places of a message lead: whether the editor can show a place, and what shows it.
 * @typedef {{ can: (place: { file: string, line: number }) => boolean, to: (place: { file: string, line: number, column: number }) => void }} Go
 */

/** @param {string} tag @param {string} className */
function element(tag, className) {
  const el = document.createElement(tag);
  el.className = className;
  return el;
}

/**
 * The lines of a message after its first, one element each, the label of a `note: ...` or
 * `help: ...` in its own span. They are spans, so a button can hold them.
 * @param {string[]} lines @param {(code: string) => string} highlight
 */
export function messageLines(lines, highlight) {
  const rows = lines.map((l) => l.trim()).filter(Boolean);
  return rows.map((row) => {
    const line = element('span', 'dg-pb-line');
    const labelled = /^(note|help): (.*)$/.exec(row);
    if (labelled) {
      const label = element('span', 'dg-label');
      label.textContent = labelled[1] + ':';
      line.append(label, ' ');
      inlineCode(line, labelled[2], highlight);
    } else inlineCode(line, row, highlight);
    return line;
  });
}

/**
 * A message as the popover shows it, the same whichever of its parts the pointer is on: its
 * severity and first line, then, when it has notes with a place, one row for its own place and
 * one for each note, with the part `pointed.part` marked as the one pointed at, then its other
 * lines (`note: ...`, `help: ...`). A place the editor can show (`go`) is a button that goes
 * there. Only the severity is in the severity's colour.
 * @param {Pointed} pointed @param {(code: string) => string} highlight @param {Go | null} [go]
 */
export function renderProblem({ d, part }, highlight, go = null) {
  const box = element('section', 'dg-pb');
  const [headline, ...rest] = d.message.split('\n');
  const head = element('div', 'dg-pb-head');
  const severity = element('span', 'dg-sev ' + d.severity);
  severity.textContent = d.severity;
  head.append(severity, ' ');
  inlineCode(head, headline, highlight);
  box.append(head);
  const notes = d.notes ?? [];
  if (notes.length) {
    const list = element('ol', 'dg-parts');
    const places = [
      { place: d, text: `the ${d.severity}` },
      ...notes.map((n) => ({ place: n, text: n.message })),
    ];
    for (const [n, { place, text }] of places.entries()) {
      const item = element('li', 'dg-part');
      const where = place.at ?? `${place.file}:${place.line}:${place.column}`;
      /** @type {HTMLElement} */
      let at;
      if (go?.can(place)) {
        at = element('button', 'dg-at');
        /** @type {HTMLButtonElement} */ (at).type = 'button';
        at.title = 'Go to ' + where;
        at.addEventListener('click', () => go.to(place));
      } else at = element('span', 'dg-at');
      at.textContent = where;
      const what = element('span', 'dg-part-text');
      inlineCode(what, text, highlight);
      item.append(at, ' ', what);
      if (n - 1 === part) {
        item.classList.add('here');
        item.setAttribute('aria-current', 'location');
        const here = element('span', 'dg-here');
        here.textContent = 'here';
        item.append(' ', here);
      }
      list.append(item);
    }
    box.append(list);
  }
  box.append(...messageLines(rest, highlight));
  return box;
}

/**
 * The popover's contents: the messages the pointer is on (`renderProblem`), then hover text
 * from the server: a declaration, a line of facts, then Markdown notes; several declarations
 * (overloads) follow one another. Each is laid out as a block.
 * @param {HTMLElement} tip @param {string} text @param {(code: string) => string} highlight
 * @param {Pointed[]} [problems] @param {Go | null} [go]
 */
export function renderTip(tip, text, highlight, problems = [], go = null) {
  tip.textContent = '';
  for (const pointed of problems) tip.append(renderProblem(pointed, highlight, go));
  /** @type {HTMLElement | null} */
  let entry = null;
  /** @type {HTMLElement | null} */
  let paragraph = null;
  /** @type {HTMLElement | null} */
  let list = null;
  let fenced = false;
  /** @type {string[]} */
  let fence = [];
  let afterSignature = false;
  /** Starts a section: its paragraph and list are new. */
  const start = () => {
    entry = document.createElement('section');
    entry.className = 'dg-s';
    tip.append(entry);
    paragraph = list = null;
    return entry;
  };
  const host = () => entry ?? start();
  for (const raw of text.split('\n')) {
    const row = raw.trimEnd();
    if (row.startsWith('```')) {
      if (fenced) {
        const block = document.createElement('pre');
        block.className = 'dg-pre';
        block.innerHTML = highlight(fence.join('\n'));
        host().append(block);
        fence = [];
      }
      fenced = !fenced;
      paragraph = list = null;
      continue;
    }
    if (fenced) {
      fence.push(raw);
      continue;
    }
    if (/^[A-Za-z_$][\w.$]*\s*::?[^=]/.test(row) || /^[A-Za-z_][\w.]*\s*:=/.test(row)) {
      start();
      const sig = document.createElement('pre');
      sig.className = 'dg-sig';
      sig.innerHTML = highlight(row);
      host().append(sig);
      afterSignature = true;
      continue;
    }
    if (!row.trim()) {
      paragraph = list = null;
      afterSignature = false;
      continue;
    }
    if (afterSignature) {
      const facts = document.createElement('div');
      facts.className = 'dg-facts';
      facts.textContent = row;
      host().append(facts);
      continue;
    }
    const item = /^\s*[-*]\s+(.*)$/.exec(row);
    if (item) {
      if (!list) {
        const into = host();
        list = document.createElement('ul');
        list.className = 'dg-ul';
        into.append(list);
        paragraph = null;
      }
      const li = document.createElement('li');
      li.className = 'dg-li';
      inlineCode(li, item[1], highlight);
      list.append(li);
      continue;
    }
    list = null;
    if (!paragraph) {
      const into = host();
      paragraph = document.createElement('p');
      paragraph.className = 'dg-p';
      into.append(paragraph);
    } else paragraph.append(' ');
    inlineCode(paragraph, row.trim(), highlight);
  }
}
