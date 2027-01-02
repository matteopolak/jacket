import assert from "node:assert/strict";
import * as path from "node:path";
import { describe, it } from "node:test";
import { completeConfiguration } from "../../src/compileTimeDebug";
import { jacketDebug, jacketDebugArguments, optimizedWarning, projectConfiguration } from "../../src/nativeDebug";

const root = path.resolve("/work/game");
const source = path.join(root, "src", "player.jai");
const inProject = (candidate: string) => candidate === path.join(root, "jacket.toml");
const nowhere = () => false;

describe("debugging a jacket project", () => {
  it("is jacket debug --test for one test, with no file to debug", () => {
    const debug = jacketDebug({ projectRoot: root, testSelection: ["--exact", "second"] }, "linux", nowhere)!;
    assert.deepEqual(jacketDebugArguments(debug, ["--release"]), ["debug", "--test", "--exact", "second", "--release"]);
    assert.equal(jacketDebug({ projectRoot: root, testSelection: [] }, "win32", nowhere), undefined);
  });

  it("is jacket debug with no target for F5 without a launch.json, whichever file is open", () => {
    const config = projectConfiguration(source, undefined, "linux", inProject)!;
    assert.deepEqual(config, { type: "jai", request: "launch", name: "Debug game", via: "project", projectRoot: root });
    const debug = jacketDebug(config, "linux", inProject)!;
    assert.deepEqual(debug, { projectRoot: root });
    assert.deepEqual(jacketDebugArguments(debug, []), ["debug"]);
  });

  it("starts from the workspace folder when no file is open", () => {
    assert.equal(projectConfiguration(undefined, root, "darwin", inProject)?.projectRoot, root);
  });

  it("passes a named file as the target, in the folder of its jacket.toml", () => {
    const debug = jacketDebug({ file: source }, "linux", inProject)!;
    assert.deepEqual(debug, { target: source, projectRoot: root });
    assert.deepEqual(jacketDebugArguments(debug, ["-quiet"]), ["debug", source, "-quiet"]);
  });

  it("debugs the open file instead of the project when it has a main of its own", () => {
    const example = path.join(root, "examples", "hello.jai");
    assert.equal(projectConfiguration(example, undefined, "linux", inProject, "main :: () {\n}\n"), undefined);
    assert.equal(projectConfiguration(source, undefined, "linux", inProject, "// main :: () {}\n")?.projectRoot, root);
  });

  it("says what to remove when the settings ask for an optimized build", () => {
    assert.equal(optimizedWarning(["-quiet"]), undefined);
    assert.equal(optimizedWarning(["--", "-O2"]), undefined, "the program's own arguments");
    assert.match(optimizedWarning(["-O2"])!, /remove -O2 from jacket\.run\.arguments/);
    assert.match(optimizedWarning(["-release"])!, /remove -release/);
  });

  it("takes the build script the Debug lens names", () => {
    const script = path.join(root, "build.jai");
    assert.deepEqual(jacketDebug({ file: source, via: "script", target: script, projectRoot: root }, "linux", nowhere), { target: script, projectRoot: root });
  });

  it("debugs a file outside a project in its own folder", () => {
    assert.deepEqual(jacketDebug({ file: source }, "linux", nowhere), { target: source, projectRoot: path.dirname(source) });
  });

  it("leaves Windows and a named program to CodeLLDB", () => {
    assert.equal(projectConfiguration(source, undefined, "linux", nowhere), undefined);
    assert.equal(projectConfiguration(source, undefined, "win32", inProject), undefined);
    assert.equal(jacketDebug({ file: source }, "win32", inProject), undefined);
    assert.equal(jacketDebug({ file: source, program: "out/game" }, "linux", inProject), undefined);
  });
});

const launchJson = path.join(root, ".vscode", "launch.json");
const debugged = (config: Record<string, unknown>, open: string) => jacketDebug({ ...completeConfiguration(config, "jai", open, inProject) } as { file?: string }, "linux", inProject);

describe("completing a jai configuration from the open editor", () => {
  it("never takes a file that is not Jai", () => {
    assert.equal(completeConfiguration({ type: "jai" }, "jai", launchJson, inProject).file, undefined);
    assert.equal(completeConfiguration({}, "jai", launchJson, inProject).file, undefined);
  });

  it("debugs the project a configuration names, not the file in the editor", () => {
    assert.deepEqual(debugged({ type: "jai", via: "project", projectRoot: root, bin: "server" }, source), { projectRoot: root });
  });

  it("runs a file of a project in the project's folder, with or without a launch.json", () => {
    assert.equal(debugged({}, source)?.projectRoot, root);
    assert.equal(debugged({ type: "jai" }, source)?.projectRoot, root);
  });
});
