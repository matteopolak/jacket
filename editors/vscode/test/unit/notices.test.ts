import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { renderNotices } from "../../scripts/notices";

describe("renderNotices", () => {
  it("writes a shared text once, with every package that uses it", () => {
    const text = renderNotices([
      { name: "a", version: "1.0.0", declared: "MIT", texts: ["MIT text"] },
      { name: "b", version: "2.0.0", declared: "MIT", texts: ["MIT text\n"] },
    ]);
    assert.equal(text.split("MIT text").length - 1, 1);
    assert.match(text, /Used by: a 1\.0\.0, b 2\.0\.0/);
  });

  it("lists a package without a license file by its declared license", () => {
    assert.match(renderNotices([{ name: "c", version: "3.0.0", declared: "ISC", texts: [] }]), /c 3\.0\.0: ISC/);
  });

  it("fails on a package with no license at all", () => {
    assert.throws(() => renderNotices([{ name: "d", version: "4.0.0", texts: [] }]), /no license: d@4\.0\.0/);
  });
});
