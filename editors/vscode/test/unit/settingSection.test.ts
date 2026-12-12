import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { isSet, sectionFor } from "../../src/settingSection";

describe("settingSection", () => {
  it("sees a value at any scope", () => {
    assert.equal(isSet(undefined), false);
    assert.equal(isSet({}), false);
    assert.equal(isSet({ workspaceFolderValue: "x" }), true);
    assert.equal(isSet({ globalValue: false }), true);
  });

  it("reads jacket.* unless only the deprecated jai.* name is set", () => {
    assert.equal(sectionFor({}, {}), "jacket");
    assert.equal(sectionFor({ globalValue: 1 }, { globalValue: 2 }), "jacket");
    assert.equal(sectionFor({}, { workspaceValue: 2 }), "jai");
  });
});
