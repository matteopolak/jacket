import assert from "node:assert/strict";
import { it } from "node:test";
import { Lifecycle } from "../../src/lifecycle";

const turns = () => new Promise((resolve) => setImmediate(resolve));

it("asks outside the queue, so an answer that restarts the server does not wait for itself", async () => {
  const lifecycle = new Lifecycle(() => assert.fail("an action failed"));
  const ran: string[] = [];
  await lifecycle.schedule(async () => {
    // "Download Toolchain" on the "jailsp was not found" warning runs a command that restarts.
    const answer = (async () => {
      await lifecycle.schedule(async () => void ran.push("restart"));
      return "downloaded";
    })();
    lifecycle.ask(answer, async (result) => void ran.push(result));
    ran.push("start");
  });
  await turns();
  assert.deepEqual(ran, ["start", "restart", "downloaded"]);
});

it("does not hold the queue for a question nobody answers", async () => {
  const lifecycle = new Lifecycle(() => assert.fail("an action failed"));
  const ran: string[] = [];
  await lifecycle.schedule(async () => lifecycle.ask(new Promise<string>(() => {}), async () => assert.fail("answered")));
  await lifecycle.schedule(async () => void ran.push("restart"));
  assert.deepEqual(ran, ["restart"]);
});

it("reports an action that fails and runs the next one", async () => {
  const failures: unknown[] = [];
  const lifecycle = new Lifecycle((error) => failures.push(error));
  await lifecycle.schedule(async () => Promise.reject(new Error("stopped")));
  lifecycle.ask(Promise.reject(new Error("no network")), async () => assert.fail("answered"));
  await lifecycle.schedule(async () => {});
  await turns();
  assert.equal(failures.length, 2);
});
