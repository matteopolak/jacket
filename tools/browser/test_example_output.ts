// The output pane under an example (crates/jacket/src/doc/site/assets/output.mjs). Its
// diagnostic colouring must match `highlight::diagnostic` in crates/jacket/src/doc/highlight.rs;
// both are checked against crates/jacket/src/doc/site/tests/fixtures/output.json.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  diagnosticHtml,
  paneClass,
  paneHtml,
} from '../../crates/jacket/src/doc/site/assets/output.mjs';

const fixture = new URL(
  '../../crates/jacket/src/doc/site/tests/fixtures/output.json',
  import.meta.url,
);
const cases: { text: string; html: string }[] = JSON.parse(readFileSync(fixture, 'utf8'));

test('diagnostics are coloured as the site build colours them', () => {
  // The page colours source lines with its Jai highlighter, which this test does not load: the
  // expected markup loses the token spans, and a highlighter given to `diagnosticHtml` is
  // asked for exactly the source lines.
  const tokens = /<span class="[kntscdafv]">([^<]*)<\/span>/g;
  for (const { text, html } of cases) {
    assert.equal(diagnosticHtml(text), html.replace(tokens, '$1'), text);
  }
});

test('source lines and fix lines go through the highlighter, other lines do not', () => {
  const seen: string[] = [];
  diagnosticHtml(' 2 |     x := 1;\n   |     ^ here\n 2 ~     y := 1;\nhelp: x := 2', (code) => {
    seen.push(code);
    return code;
  });
  assert.deepEqual(seen, ['     x := 1;', '     y := 1;']);
});

test('a note after its place gets the place muted and the label coloured', () => {
  assert.equal(
    diagnosticHtml('main.jai:4:12: note: expected because of this type'),
    '<span class="dm">main.jai:4:12: </span><span class="dh">note:</span>' +
      ' expected because of this type',
  );
});

// The same strings are expected from `ExampleOutput` in tests/suite.jai.
const status = (label: string) =>
  `<span class="ex-st" role="img" aria-label="${label}" title="${label}"></span>`;

test('the pane has the markup the site build prints', () => {
  assert.equal(paneClass('ok'), 'ex-out');
  assert.equal(paneClass('bad'), 'ex-out bad');
  assert.equal(paneClass('busy'), 'ex-out busy');
  assert.equal(paneHtml('Ran', '1 &lt; 2'), `${status('Ran')}<pre>1 &lt; 2</pre>`);
  assert.equal(paneHtml('Ran', ''), `${status('Ran')}<span class="ex-none">No output</span>`);
  assert.equal(
    paneHtml('Failed', '<span class="de">error</span>'),
    `${status('Failed')}<pre><span class="de">error</span></pre>`,
  );
});
