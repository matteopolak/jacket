import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import * as path from "node:path";
import { describe, it } from "node:test";
import { adapterCommand, attachConfiguration, compileTimeConfiguration, completeConfiguration, followOn } from "../../src/compileTimeDebug";

const manifest = JSON.parse(readFileSync(path.join(__dirname, "..", "..", "..", "package.json"), "utf8"));
const debuggers: { type: string; initialConfigurations: Record<string, unknown>[]; configurationAttributes: Record<string, { properties: Record<string, unknown>; required?: string[] }> }[] = manifest.contributes.debuggers;
const compileTime = debuggers.find((d) => d.type === "jai-compile-time")!;

describe("the compile-time debug adapter", () => {
  it("is jaic speaking the protocol on its standard streams for a file", () => {
    assert.deepEqual(adapterCommand({ via: "file" }, "/p/main.jai", ["-O1"]), {
      tool: "jaic",
      args: ["/p/main.jai", "-debug_compile_time=stdio", "-O1"],
      cwd: "/p",
    });
  });

  it("is jacket build --debug-meta for a build script, in the project's folder", () => {
    assert.deepEqual(adapterCommand({ via: "script", target: "/p/build.jai", projectRoot: "/p", args: ["-quiet"] }, "/p/build.jai", []), {
      tool: "jacket",
      args: ["build", "/p/build.jai", "--debug-meta=stdio", "-quiet"],
      cwd: "/p",
    });
  });

  it("builds the file itself when a project launch names no target", () => {
    assert.deepEqual(adapterCommand({ via: "project" }, "/p/src/main.jai", []).args, ["build", "/p/src/main.jai", "--debug-meta=stdio"]);
  });
});

describe("attaching to a compiler that waits", () => {
  it("reads the port and the token the compiler wrote", () => {
    assert.deepEqual(attachConfiguration('{"host":"127.0.0.1","port":5678,"token":"ab12"}\n', "Attach"), {
      type: "jai-compile-time",
      request: "attach",
      name: "Attach",
      port: 5678,
      token: "ab12",
    });
  });

  it("refuses a report that is not complete", () => {
    assert.equal(attachConfiguration("", "x"), undefined);
    assert.equal(attachConfiguration('{"port":5678}', "x"), undefined);
    assert.equal(attachConfiguration("jaic: debugger listening", "x"), undefined);
  });
});

describe("chaining the built program after the compile-time session", () => {
  it("starts the named configuration only after a clean exit", () => {
    assert.equal(followOn({ followWith: "Debug main.jai" }, 0), "Debug main.jai");
    assert.equal(followOn({ followWith: "Debug main.jai" }, 1), undefined);
    assert.equal(followOn({ followWith: "Debug main.jai" }, undefined), undefined);
    assert.equal(followOn({}, 0), undefined);
    assert.equal(followOn({ followWith: "" }, 0), undefined);
  });
});

describe("the provided launch configurations", () => {
  it("is contributed for Jai files with both requests described", () => {
    assert.ok(compileTime, "the manifest contributes a jai-compile-time debugger");
    assert.ok("followWith" in compileTime.configurationAttributes.launch.properties);
    assert.deepEqual(compileTime.configurationAttributes.attach.required, ["port", "token"]);
  });

  it("start the compiler or jacket as the adapter", () => {
    for (const configuration of compileTime.initialConfigurations) {
      assert.equal(configuration.type, "jai-compile-time");
      assert.equal(configuration.request, "launch");
      const file = String(configuration.file).replace("${file}", "/p/main.jai").replace("${workspaceFolder}", "/p");
      const command = adapterCommand(configuration as never, file, []);
      assert.ok(command.args.some((a) => a.startsWith("-debug_compile_time=") || a.startsWith("--debug-meta=")), JSON.stringify(command));
    }
  });

  it("includes one that F5 uses for the build script", () => {
    const script = compileTime.initialConfigurations.find((c) => c.via === "script");
    assert.ok(script);
    assert.equal(adapterCommand(script as never, "/p/build.jai", []).tool, "jacket");
  });

  it("is what a lens or a command builds for a program", () => {
    const config = compileTimeConfiguration({ file: "/p/main.jai", via: "script", target: "/p/build.jai", projectRoot: "/p" });
    assert.equal(config.type, "jai-compile-time");
    assert.equal(adapterCommand(config, config.file as string, []).args[0], "build");
  });
});

const none = () => false;

describe("starting without a launch.json", () => {

  it("fills type, request, name and file from the open file when VS Code passes an empty configuration", () => {
    assert.deepEqual(completeConfiguration({}, "jai-compile-time", "/p/first.jai", none), {
      type: "jai-compile-time",
      request: "launch",
      name: "Debug compile time of first.jai",
      file: "/p/first.jai",
      via: "file",
      target: "/p/first.jai",
      projectRoot: "/p",
    });
    const program = completeConfiguration({}, "jai", "/p/first.jai", none);
    assert.equal(program.type, "jai");
    assert.equal(program.name, "Debug first.jai");
  });

  it("starts a build script through its script, and a file beside a build.jai through the project", () => {
    assert.equal(completeConfiguration({}, "jai", "/p/build.jai", none).via, "script");
    const beside = completeConfiguration({}, "jai", "/p/src/main.jai", (candidate) => candidate === "/p/src/build.jai");
    assert.equal(beside.via, "project");
    assert.equal(beside.projectRoot, "/p/src");
  });

  it("leaves a configuration the user wrote alone, filling only what it lacks", () => {
    const mine = { type: "jai-compile-time", request: "launch", name: "Mine", file: "${file}", via: "file" };
    assert.deepEqual(completeConfiguration(mine, "jai-compile-time", "/p/open.jai", () => true), mine);
    assert.equal(completeConfiguration({ type: "jai-compile-time", file: "/q/a.jai" }, "jai-compile-time", "/p/open.jai", none).request, "launch");
  });
});

describe("the editor's Run button", () => {
  const menu: { command: string; group?: string }[] = manifest.contributes.menus["editor/title/run"];
  const titles = Object.fromEntries(manifest.contributes.commands.map((c: { command: string; title: string }) => [c.command, c.title]));

  it("offers the debug variants after Run, which stays first", () => {
    assert.deepEqual(menu.map((m) => m.command), ["jacket.runFile", "jacket.debugFile", "jacket.debugCompileTime"]);
    assert.deepEqual(menu.map((m) => titles[m.command]), ["Run File", "Debug File", "Debug Compile-Time Code"]);
    const groups = menu.map((m) => m.group ?? "");
    assert.deepEqual(groups, groups.toSorted());
  });
});
