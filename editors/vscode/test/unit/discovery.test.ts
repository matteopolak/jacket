import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { type Environment, MissingConfiguredTool, expandPath, findCompiler, findFormatter, findJacket, findServer, onPath } from "../../src/discovery";

function machine(files: string[], options: Partial<Environment> = {}): Environment {
  const set = new Set(files);
  return {
    platform: "linux",
    pathVariable: "/usr/bin:/opt/jai/bin",
    home: "/home/me",
    isFile: (file) => set.has(file),
    ...options,
  };
}

describe("binary discovery", () => {
  it("prefers jacket.server.path over PATH", () => {
    const env = machine(["/custom/jailsp", "/usr/bin/jailsp"]);
    assert.deepEqual(findServer({ serverPath: "/custom/jailsp" }, env), { path: "/custom/jailsp", source: "setting" });
  });

  it("reports a configured path that does not exist instead of falling back", () => {
    const env = machine(["/usr/bin/jailsp"]);
    assert.throws(() => findServer({ serverPath: "/missing/jailsp" }, env), MissingConfiguredTool);
  });

  it("finds jailsp on PATH", () => {
    const env = machine(["/opt/jai/bin/jailsp"]);
    assert.deepEqual(findServer({}, env), { path: "/opt/jai/bin/jailsp", source: "path" });
  });

  it("finds jailsp next to jacket.compiler.path", () => {
    const env = machine(["/opt/jaic-0.3/jaic", "/opt/jaic-0.3/jailsp"], { pathVariable: "/usr/bin" });
    assert.deepEqual(findServer({ compilerPath: "/opt/jaic-0.3/jaic" }, env), {
      path: "/opt/jaic-0.3/jailsp",
      source: "next to jaic",
    });
  });

  it("finds jailsp next to the jaic on PATH", () => {
    // Only jaic is linked into the bin folder... then jailsp must be beside it to count.
    const env = machine(["/opt/jai/bin/jaic", "/opt/jai/bin/jailsp"], { pathVariable: "/opt/jai/bin" });
    assert.equal(findServer({}, env)?.source, "path");
    const unlinked = machine(["/usr/local/jai/jaic", "/usr/local/jai/jailsp"], { pathVariable: "/usr/local/jai-bin" });
    assert.equal(findServer({ compilerPath: "/usr/local/jai/jaic" }, unlinked)?.source, "next to jaic");
  });

  it("falls back to the downloaded toolchain last", () => {
    const env = machine(["/storage/toolchain/0.3.0/jacket-linux-x64/jailsp"]);
    assert.deepEqual(findServer({}, env, "/storage/toolchain/0.3.0/jacket-linux-x64"), {
      path: "/storage/toolchain/0.3.0/jacket-linux-x64/jailsp",
      source: "toolchain",
    });
    const both = machine(["/usr/bin/jailsp", "/storage/t/jailsp"]);
    assert.equal(findServer({}, both, "/storage/t")?.source, "path");
  });

  it("returns undefined when nothing is installed", () => {
    assert.equal(findServer({}, machine([])), undefined);
    assert.equal(findCompiler({}, machine([])), undefined);
    assert.equal(findFormatter({}, machine([])), undefined);
  });

  it("finds jaifmt next to jaic or jailsp", () => {
    const env = machine(["/a/jaic", "/a/jaifmt"], { pathVariable: "" });
    assert.deepEqual(findFormatter({ compilerPath: "/a/jaic" }, env), { path: "/a/jaifmt", source: "next to jaic" });
    const server = machine(["/b/jailsp", "/b/jaifmt"], { pathVariable: "" });
    assert.deepEqual(findFormatter({ serverPath: "/b/jailsp" }, server), { path: "/b/jaifmt", source: "next to jailsp" });
  });

  it("finds jacket like jaifmt: its setting, PATH, next to jaic, the toolchain", () => {
    const env = machine(["/custom/jacket", "/usr/bin/jacket"]);
    assert.deepEqual(findJacket({ jacketPath: "/custom/jacket" }, env), { path: "/custom/jacket", source: "setting" });
    assert.throws(() => findJacket({ jacketPath: "/missing/jacket" }, env), MissingConfiguredTool);
    assert.deepEqual(findJacket({}, env), { path: "/usr/bin/jacket", source: "path" });
    const beside = machine(["/a/jaic", "/a/jacket"], { pathVariable: "" });
    assert.deepEqual(findJacket({ compilerPath: "/a/jaic" }, beside), { path: "/a/jacket", source: "next to jaic" });
    const toolchain = machine(["/t/jacket"], { pathVariable: "" });
    assert.deepEqual(findJacket({}, toolchain, "/t"), { path: "/t/jacket", source: "toolchain" });
    assert.equal(findJacket({}, machine([])), undefined);
  });

  it("uses .exe names and PATHEXT on Windows", () => {
    const env = machine(["C:\\jai\\jailsp.exe", "C:\\tools\\jaic.EXE", "C:\\tools\\jailsp.exe"], {
      platform: "win32",
      pathVariable: "C:\\nothing;C:\\jai",
      pathExt: ".COM;.EXE",
    });
    assert.equal(onPath("jailsp", env), "C:\\jai\\jailsp.exe");
    assert.deepEqual(findServer({ compilerPath: "C:\\tools\\jaic.EXE" }, { ...env, pathVariable: "" }), {
      path: "C:\\tools\\jailsp.exe",
      source: "next to jaic",
    });
  });

  it("expands ~ and ${env:NAME}", () => {
    const env = machine([]);
    assert.equal(expandPath("~/jai/jailsp", env), "/home/me/jai/jailsp");
    assert.equal(expandPath("${env:JAI_HOME}/jailsp", env, { JAI_HOME: "/opt/jai" }), "/opt/jai/jailsp");
  });
});

describe("preferring the downloaded toolchain", () => {
  const files = ["/usr/bin/jailsp", "/usr/bin/jaic", "/tc/jailsp", "/tc/jaic"];
  it("picks the download over PATH when asked", () => {
    const env = machine(files);
    assert.deepEqual(findServer({ preferToolchain: true }, env, "/tc"), { path: "/tc/jailsp", source: "toolchain" });
    assert.deepEqual(findCompiler({ preferToolchain: true }, env, "/tc"), { path: "/tc/jaic", source: "toolchain" });
  });

  it("keeps PATH first by default and falls back to PATH without a download", () => {
    const env = machine(files);
    assert.equal(findServer({}, env, "/tc")?.path, "/usr/bin/jailsp");
    assert.equal(findServer({ preferToolchain: true }, env)?.path, "/usr/bin/jailsp");
  });

  it("still honours jacket.server.path", () => {
    const env = machine([...files, "/custom/jailsp"]);
    assert.equal(findServer({ serverPath: "/custom/jailsp", preferToolchain: true }, env, "/tc")?.source, "setting");
  });
});
