import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { type ProgramArgument, debugConfiguration, runInvocation } from "../../src/programLens";

const alone: ProgramArgument = { uri: "file:///p/tool.jai", file: "/p/tool.jai", via: "file", target: "/p/tool.jai", projectRoot: "/p" };
const entry: ProgramArgument = { ...alone, file: "/p/app.jai", via: "project", target: "/p/app.jai" };
const scripted: ProgramArgument = { ...alone, file: "/p/src/app.jai", via: "script", target: "/p/build.jai" };

describe("the Run lens", () => {
  it("builds and runs a file nothing else builds natively, in its folder", () => {
    assert.deepEqual(runInvocation(alone, ["-O1"]), { tool: "jacket", args: ["run", "/p/tool.jai", "-O1"], cwd: "/p" });
  });

  it("runs a project entry through jacket in the project", () => {
    assert.deepEqual(runInvocation(entry, []), { tool: "jacket", args: ["run", "/p/app.jai"], cwd: "/p" });
  });

  it("runs the build script, not the file, when a script adds the file", () => {
    assert.deepEqual(runInvocation(scripted, ["-O1"]), { tool: "jacket", args: ["run", "/p/build.jai", "-O1"], cwd: "/p" });
  });
});

describe("the Debug lens", () => {
  it("launches the jai debug configuration with how the program is built", () => {
    assert.deepEqual(debugConfiguration(scripted), {
      type: "jai",
      request: "launch",
      name: "Debug app.jai",
      file: "/p/src/app.jai",
      via: "script",
      target: "/p/build.jai",
      projectRoot: "/p",
    });
  });
});
