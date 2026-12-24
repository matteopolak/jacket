import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { runBuild } from "../../src/buildRun";

const run = (script: string) => runBuild(process.execPath, ["-e", script], {}, process.cwd());

describe("a build before debugging", () => {
  it("succeeds however much it prints", async () => {
    assert.equal(await run('process.stdout.write("x".repeat(4 << 20))'), undefined);
  });

  it("fails with the end of its output", async () => {
    const output = await run('process.stdout.write("x".repeat(4 << 20)); process.stderr.write("the error"); process.exitCode = 1');
    assert.ok(output && output.length <= 128 * 1024, String(output?.length));
    assert.match(output, /the error/);
  });

  it("fails when the compiler cannot start", async () => {
    assert.match((await runBuild("/no/such/jaic", [], {}, process.cwd())) ?? "", /ENOENT/);
  });
});
