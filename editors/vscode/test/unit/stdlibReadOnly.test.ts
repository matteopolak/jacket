import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { protectsStdlib, withinFolder } from "../../src/stdlibReadOnly";

const root = "/opt/jacket/stdlib";
const file = "/opt/jacket/stdlib/Basic/module.jai";

describe("withinFolder", () => {
  it("accepts the folder itself and what is below it", () => {
    assert.ok(withinFolder(root, root));
    assert.ok(withinFolder(file, root));
  });

  it("rejects siblings that share a name prefix and parents", () => {
    assert.ok(!withinFolder("/opt/jacket/stdlib-extra/a.jai", root));
    assert.ok(!withinFolder("/opt/jacket", root));
  });

  it("ignores case and separators on Windows paths", () => {
    assert.ok(withinFolder("C:\\Jacket\\Stdlib\\Basic\\module.jai", "c:/jacket/stdlib", true));
    assert.ok(!withinFolder("C:\\Jacket\\Stdlib\\Basic\\module.jai", "c:/jacket/stdlib"));
  });
});

describe("protectsStdlib", () => {
  it("protects stdlib files when no open folder holds the stdlib (auto)", () => {
    assert.ok(protectsStdlib("auto", file, root, ["/work/project"]));
    assert.ok(protectsStdlib("auto", file, root, []));
  });

  it("leaves other files alone", () => {
    assert.ok(!protectsStdlib("auto", "/work/project/a.jai", root, []));
    assert.ok(!protectsStdlib("always", "/work/project/a.jai", root, []));
  });

  it("keeps the stdlib editable when it is inside an open folder (auto)", () => {
    assert.ok(!protectsStdlib("auto", file, root, ["/opt/jacket"]));
    assert.ok(!protectsStdlib("auto", file, root, ["/work", root]));
  });

  it("keeps it editable when the open folder is inside the stdlib (auto)", () => {
    assert.ok(!protectsStdlib("auto", file, root, ["/opt/jacket/stdlib/Basic"]));
  });

  it("always protects with `always`, even inside a workspace folder", () => {
    assert.ok(protectsStdlib("always", file, root, ["/opt/jacket"]));
  });

  it("never protects with `never`", () => {
    assert.ok(!protectsStdlib("never", file, root, []));
  });

  it("protects nothing when the stdlib folder is not known", () => {
    assert.ok(!protectsStdlib("always", file, undefined, []));
  });
});
