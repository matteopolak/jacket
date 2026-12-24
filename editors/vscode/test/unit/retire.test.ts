import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { retire } from "../../src/retire";

describe("replacing a language client", () => {
  it("goes on when a client that failed to start refuses to stop and to be disposed", async () => {
    const asked: string[] = [];
    const warned: string[] = [];
    const refuse = (what: string) => () => {
      asked.push(what);
      return Promise.reject(new Error("Client is not running"));
    };
    await retire({ stop: refuse("stop"), dispose: refuse("dispose") }, (message) => warned.push(message));
    assert.deepEqual(asked, ["stop", "dispose"]);
    assert.equal(warned.length, 2);
  });
});
