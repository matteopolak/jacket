import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { generatedStop, parseGenerated } from "../../src/generatedCode";

const address = "jai-expansion:///app/keywords.jai?6:4:9f2c61d07a3b8e45";

describe("the address of generated text", () => {
  it("names the file and place of the #insert and the hash of the text", () => {
    assert.deepEqual(parseGenerated(address), { file: "/app/keywords.jai", line: 6, character: 4, hash: "9f2c61d07a3b8e45" });
  });

  it("reads the address as VS Code hands it back, percent-encoded", () => {
    const encoded = "jai-expansion:///my%20app/keywords.jai?6%3A4%3A9f2c61d07a3b8e45";
    assert.deepEqual(parseGenerated(encoded), { file: "/my app/keywords.jai", line: 6, character: 4, hash: "9f2c61d07a3b8e45" });
  });

  it("reads the address with the empty host dropped, as VS Code writes it", () => {
    assert.deepEqual(parseGenerated("jai-expansion:/app/keywords.jai?6:4:9f2c61d07a3b8e45"), {
      file: "/app/keywords.jai",
      line: 6,
      character: 4,
      hash: "9f2c61d07a3b8e45",
    });
  });

  it("has no hash for the expansion of a macro call or a #run", () => {
    assert.deepEqual(parseGenerated("jai-expansion:///app/main.jai?3:1"), { file: "/app/main.jai", line: 3, character: 1 });
  });

  it("is not made of anything else", () => {
    assert.equal(parseGenerated("file:///app/main.jai"), undefined);
    assert.equal(parseGenerated("jai-expansion:///app/main.jai"), undefined);
    assert.equal(parseGenerated("jai-expansion:///app/main.jai?x:y"), undefined);
    assert.equal(parseGenerated("jai-expansion:///app/main.jai?:"), undefined);
  });
});

describe("a stack frame in generated text", () => {
  it("is shown at the #insert that made the text, at the line it stopped at", () => {
    assert.deepEqual(generatedStop({ line: 2, source: { path: address } }), {
      site: { file: "/app/keywords.jai", line: 6, character: 4, hash: "9f2c61d07a3b8e45" },
      document: address,
      line: 1,
    });
  });

  it("is not a frame in a file", () => {
    assert.equal(generatedStop({ line: 9, source: { path: "/app/keywords.jai" } }), undefined);
    assert.equal(generatedStop({ line: 9 }), undefined);
  });
});
