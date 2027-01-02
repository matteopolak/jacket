import assert from "node:assert/strict";
import { it } from "node:test";
import { docCodeSpans } from "../../src/docCode";

it("finds the lines of a fenced block in line comments", () => {
  const spans = docCodeSpans(["/// Adds.", "/// ```jai", "/// x := 1;", "///   y := 2;", "/// ```", "/// after", "z := 3;"]);
  assert.deepEqual(spans, [
    { line: 2, start: 4, end: 11 },
    { line: 3, start: 6, end: 13 },
  ]);
});

it("accepts an unmarked fence and rejects other languages", () => {
  assert.equal(docCodeSpans(["// ```", "// a;", "// ```"]).length, 1);
  assert.equal(docCodeSpans(["// ```rust", "// let a;", "// ```"]).length, 0);
});

it("ends a block when the comment does", () => {
  assert.deepEqual(docCodeSpans(["// ```jai", "// a;", "b := 1;"]).map((s) => s.line), [1]);
});

it("finds fenced blocks in block comments, with or without a leading star", () => {
  const spans = docCodeSpans(["/*", " * ```jai", " * a := 1;", " * ```", " */", "/*", "```", "b;", "```", "*/", "c := 1;"]);
  assert.deepEqual(spans.map((s) => s.line), [2, 7]);
  assert.deepEqual(spans[0], { line: 2, start: 3, end: 10 });
});

it("ignores fences in code and after a block comment closes", () => {
  assert.deepEqual(docCodeSpans(["s := \"```\";", "x;", "/* ```jai", "a;", "*/", "b;"]).map((s) => s.line), [3]);
});

it("does not treat a line comment inside a block as closing it", () => {
  assert.deepEqual(docCodeSpans(["/*", "// x */", "// ```jai", "a;", "```", "*/"]).map((s) => s.line), []);
});

it("takes the first comma-separated word of the info string as the language", () => {
  const lines = ["// ```jai,ignore", "// a;", "// ```", "// ``` jai, no_run", "// b;", "// ```", "// ```jaiish", "// c;", "// ```", "// ```rust,jai", "// d;", "// ```"];
  assert.deepEqual(docCodeSpans(lines).map((s) => s.line), [1, 4]);
});

it("does not take a /* inside a string for the start of a comment", () => {
  const spans = docCodeSpans(['pattern := "assets/*.png";', 'quoted := "\\"/*";', "/// ```jai", "/// x := 1;", "/// ```"]);
  assert.deepEqual(spans.map((s) => s.line), [3]);
});
