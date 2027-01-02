import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { buildArguments, jacketBuildArguments, programPath, reportedProgram, splitArguments } from "../../src/debugBuild";

describe("debug build", () => {
  it("builds at -O0 into the program, before the extra arguments", () => {
    assert.deepEqual(buildArguments("/p/main.jai", "/p/main", ["-O2"]), ["/p/main.jai", "-O0", "-exe", "/p/main", "-O2"]);
  });

  it("gives what follows -- to the program, not to the build", () => {
    assert.deepEqual(splitArguments(["-quiet", "--", "x", "--"]), { build: ["-quiet"], program: ["x", "--"] });
    assert.deepEqual(splitArguments(["-quiet"]), { build: ["-quiet"], program: [] });
  });

  it("puts the program next to the file, with .exe on Windows", () => {
    assert.equal(programPath("/p/main.jai", "linux"), "/p/main");
    assert.equal(programPath("/p/main.jai", "win32"), "/p/main.exe");
  });
});

describe("debugging a program a project or a build script builds", () => {
  it("builds with jacket, the target first", () => {
    assert.deepEqual(jacketBuildArguments("/p/build.jai", ["-O1"]), ["build", "/p/build.jai", "-O1"]);
  });

  it("runs the executable the build reported, the last line of the report", () => {
    assert.equal(reportedProgram("/p/out/old\n/p/out/app\n\n"), "/p/out/app");
    assert.equal(reportedProgram("/p/out/app.exe\r\n"), "/p/out/app.exe");
    assert.equal(reportedProgram("  \n"), undefined);
  });

  it("runs the program a configuration's bin names, of those the build reported", () => {
    const report = "/p/out/server.exe\n/p/out/client.exe\n";
    assert.equal(reportedProgram(report, "server"), "/p/out/server.exe");
    assert.equal(reportedProgram(report, "other"), undefined);
  });
});
