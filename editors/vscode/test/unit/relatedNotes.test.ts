import assert from "node:assert/strict";
import { it } from "node:test";
import { relatedNoteRanges } from "../../src/relatedNotes";

const HINT = 3;

it("underlines the hints that mark a note of the toolchain's diagnostics", () => {
  const found = relatedNoteRanges(
    [
      { range: "error", severity: 0, source: "jaic" },
      { range: "call", severity: HINT, source: "jaic", data: { related: true } },
      { range: "label", severity: HINT, source: "jailint", data: { related: true } },
    ],
    HINT,
  );
  assert.deepEqual(found, ["call", "label"]);
});

it("leaves other hints alone", () => {
  const found = relatedNoteRanges(
    [
      // Unreachable code: a hint the editor fades.
      { range: "dead", severity: HINT, source: "jaic" },
      { range: "other", severity: HINT, source: "another-tool", data: { related: true } },
      { range: "flag", severity: HINT, source: "jaic", data: { related: "yes" } },
      { range: "null", severity: HINT, source: "jaic", data: null },
      { range: "error", severity: 0, source: "jaic", data: { related: true } },
    ],
    HINT,
  );
  assert.deepEqual(found, []);
});
