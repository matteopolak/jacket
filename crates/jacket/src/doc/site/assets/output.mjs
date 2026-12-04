// @ts-check
// The pane under an example, as the site build prints it (`ExampleOutput` in examples.jai and
// `diagnostic` in highlight.rs) and as a run in the page prints it. The cases in
// tests/fixtures/output.json check all of them give the same markup.
// Nothing here touches the page, so tools/browser/test_example_output.ts runs it under Node.

/** @param {string} text */
export function escapeHtml(text) {
  return text
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/[^]/g, function (c) {
      return isControl(c.charCodeAt(0)) ? '?' : c;
    });
}

/** A control character other than tab, newline and carriage return. @param {number} code */
function isControl(code) {
  return (code < 0x20 && code !== 0x09 && code !== 0x0a && code !== 0x0d) || code === 0x7f;
}

/** @param {string} cls @param {string} text */
function span(cls, text) {
  return '<span class="' + cls + '">' + escapeHtml(text) + '</span>';
}

/**
 * Splits a compiler message's `file:line:col: ` place from what follows it. A line without one
 * comes back whole, with an empty place.
 * @param {string} line
 * @returns {[string, string]}
 */
function located(line) {
  const at = line.indexOf(': ');
  if (at < 0) return ['', line];
  const place = line.slice(0, at);
  const last = place.slice(place.lastIndexOf(':') + 1);
  if (!/^[0-9]+$/.test(last) || place.includes(' ')) return ['', line];
  return [line.slice(0, at + 2), line.slice(at + 2)];
}

/**
 * Marks (`^^^`) and what follows them: the space before the label, kept as written, then the
 * label, both in the class of the marks.
 * @param {string} cls
 * @param {string} run
 * @param {string} after
 */
function labelled(cls, run, after) {
  const label = after.trimStart();
  return (
    span(cls, run) +
    escapeHtml(after.slice(0, after.length - label.length)) +
    (label ? span(cls, label) : '')
  );
}

/**
 * A line of the snippet, in either layout: `  5 | code`, `    |   ^^^ label`, a fix line
 * `  5 ~ code`, or `  5 │ code`, `    · ━━━ label`, `    ┆`.
 * @param {string} line @param {string} level @param {(code: string) => string} highlight
 */
function gutterLine(line, level, highlight) {
  const body = line.trimStart();
  const number = /^[0-9]*/.exec(body)?.[0].length ?? 0;
  const bar = body.slice(number).trimStart();
  const sign = bar.charAt(0);
  if (number === 0 && body.startsWith('^')) {
    // The marker line of a message without a gutter.
    const run = /^\^*/.exec(body)?.[0].length ?? 0;
    return (
      escapeHtml(line.slice(0, line.length - body.length)) +
      labelled(level, body.slice(0, run), body.slice(run))
    );
  }
  if (!sign || !'|│·┆~+-'.includes(sign)) return escapeHtml(line);
  let html = escapeHtml(line.slice(0, line.length - bar.length));
  const rest = bar.slice(1);
  /** @type {Record<string, string>} */
  const classes = { '~': 'dc', '+': 'da', '-': 'dd' };
  html += span(classes[sign] ?? 'dm', sign);
  const marks = rest.trimStart();
  // Only a line without a number can be markers: `5 |     -x` is code. A multi-line label's
  // connector (`│ `) may come first; its end is `╰───` (`\___`).
  const mark =
    number === 0 && '|│·'.includes(sign)
      ? /^([│|] +)?([\^━]+|[-─]+|[╰\\][─_]*)(.*)$/.exec(marks)
      : null;
  if (mark) {
    html += escapeHtml(rest.slice(0, rest.length - marks.length));
    const lead = mark[1] ?? '';
    if (lead) html += span('dk', lead.charAt(0)) + lead.slice(1);
    const cls = /^[\^━]/.test(mark[2]) ? level : 'dk';
    html += labelled(cls, mark[2], mark[3]);
  } else if (number > 0) {
    // A numbered line is source code (or a fix to it), maybe after a multi-line label's `╭`/`│`.
    const connector = /^ [╭│] /.exec(rest);
    html += connector
      ? ' ' + span('dk', rest.charAt(1)) + ' ' + highlight(rest.slice(3))
      : highlight(rest);
  } else {
    html += escapeHtml(rest);
  }
  return html;
}

/**
 * A compiler message as HTML, its parts coloured by class: `de`/`dw` the severity, `dm` places
 * and gutters, `dh` notes and help, `dk` secondary marks, `dc`/`da`/`dd` a fix's changes.
 * Numbered source lines go through `highlight` (the page's Jai highlighter, as `highlight.rs`
 * colours them), and are only escaped without one.
 * Keep in step with `diagnostic` in highlight.rs.
 * @param {string} text @param {(code: string) => string} [highlight]
 */
export function diagnosticHtml(text, highlight = escapeHtml) {
  let level = 'de';
  return text
    .split(/\r?\n/)
    .map((line) => {
      const trimmed = line.trimStart();
      const indent = line.slice(0, line.length - trimmed.length);
      const [place, header] = located(trimmed);
      const kind = ['error', 'warning'].find(
        (k) => header.startsWith(k) && ['[', ':'].includes(header.charAt(k.length)),
      );
      if (kind) {
        level = kind === 'error' ? 'de' : 'dw';
        const colon = header.includes(':') ? header.indexOf(':') : header.length;
        return (
          escapeHtml(indent) +
          (place ? span('dm', place) : '') +
          span(level, header.slice(0, colon)) +
          escapeHtml(header.slice(colon))
        );
      }
      if (trimmed.startsWith('--> ')) {
        return escapeHtml(indent) + span('dm', '-->') + ' ' + escapeHtml(trimmed.slice(4));
      }
      if (trimmed.startsWith('╭─[') && trimmed.endsWith(']')) {
        return (
          escapeHtml(indent) +
          span('dm', '╭─[') +
          escapeHtml(trimmed.slice(3, -1)) +
          span('dm', ']')
        );
      }
      if (trimmed === '╰─') return escapeHtml(indent) + span('dm', trimmed);
      const label = ['= note:', '= help:', 'help:', 'note:'].find((l) => header.startsWith(l));
      if (label) {
        return (
          escapeHtml(indent) +
          (place ? span('dm', place) : '') +
          span('dh', label) +
          escapeHtml(header.slice(label.length))
        );
      }
      return gutterLine(line, level, highlight);
    })
    .join('\n');
}

/**
 * The classes of the pane: `ok`, `bad` (the run failed) or `busy` (a run is under way).
 * @param {'ok' | 'bad' | 'busy'} state
 */
export function paneClass(state) {
  return 'ex-out' + (state === 'ok' ? '' : ' ' + state);
}

/**
 * The status icon in the pane's corner. `label` is its tooltip and accessible name.
 * @param {string} label
 */
export function statusHtml(label) {
  const l = escapeHtml(label);
  return '<span class="ex-st" role="img" aria-label="' + l + '" title="' + l + '"></span>';
}

/**
 * What is inside the pane: the status icon, then what the run printed (`html`, already
 * escaped or coloured) or a muted note when it printed nothing.
 * @param {string} label @param {string} html
 */
export function paneHtml(label, html) {
  const body = html ? '<pre>' + html + '</pre>' : '<span class="ex-none">No output</span>';
  return statusHtml(label) + body;
}
