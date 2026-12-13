import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { OfferedUpdates, UPGRADE_COMMAND, type UpdateAvailable, offerFor } from "../../src/updateNotice";

const update: UpdateAvailable = {
  latest: "0.43.0",
  current: "0.42.0",
  message: "jacket 0.43.0 is available (you have 0.42.0); run `jacket upgrade`",
};

describe("update notice", () => {
  it("tells a user-installed toolchain to run jacket upgrade, with the command to copy", () => {
    for (const source of ["path", "setting"]) {
      const offer = offerFor(update, source);
      assert.equal(offer.text, `Jacket: ${update.message}`);
      assert.equal(offer.command, UPGRADE_COMMAND);
    }
  });

  it("tells the downloaded toolchain's user to update the extension, with no command", () => {
    const offer = offerFor(update, "toolchain");
    assert.ok(offer.text.includes("0.43.0") && offer.text.includes("Update the Jai extension"), offer.text);
    assert.equal(offer.command, undefined);
  });

  it("offers a release once, and a newer one again", () => {
    const offered = new OfferedUpdates();
    assert.equal(offered.first(update), true);
    assert.equal(offered.first(update), false);
    assert.equal(offered.first({ ...update, latest: "0.44.0" }), true);
  });
});
