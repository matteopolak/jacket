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
  for (const { text, html } of cases) assert.equal(diagnosticHtml(text), html, text);
});

test('a note after its place gets the place muted and the label coloured', () => {
  assert.equal(
    diagnosticHtml('main.jai:4:12: note: expected because of this type'),
    '<span class="dm">main.jai:4:12: </span><span class="dh">note:</span>' +
      ' expected because of this type',
  );
});

// The same strings are expected from `ExampleOutput` in tests/suite.jai.
test('the pane has the markup the site build prints', () => {
  const status = (label: string) =>
    `<span class="ex-st" role="img" aria-label="${label}" title="${label}"></span>`;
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
