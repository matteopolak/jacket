// F5 in a jacket project with no launch.json: a real `jacket debug` builds a small project and runs
// it under the machine's `lldb-dap` (see ../run.ts). Without `lldb-dap` it fails with the command
// that installs it. The project is made outside the workspace, whose files the other tests check.
import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import * as path from "node:path";
import * as vscode from "vscode";

const PROGRAM = `#import "Basic";

main :: () {
    total := 0;

    for 1..3 total += it;

    print("total %\\n", total);
}
`;

const SETTINGS = `#import "Basic";
#import "File";

getenv :: (name: *u8) -> *u8 #foreign libc;
libc :: #system_library "libc";

main :: () {
    args := get_command_line_arguments();
    print("args %\\n", args.count);

    for 1..args.count - 1 print("arg %\\n", args[it]);

    print("env %\\n", to_string(getenv("GREETING".data)));
    print("data %\\n", read_entire_file("data.txt"));
    total := 0;

    for 1..5 {
        total += it;
    }

    print("total %\\n", total);
}
`;

const EXAMPLE = `#import "Basic";

main :: () {
    print("the example\\n");
}
`;

interface Message {
  type?: string;
  event?: string;
  command?: string;
  success?: boolean;
  message?: string;
  body?: { reason?: string; output?: string; exitCode?: number };
}

async function until<T>(what: string, read: () => T | undefined): Promise<T> {
  const deadline = Date.now() + 90_000;
  for (;;) {
    const value = read();
    if (value !== undefined) return value;
    if (Date.now() > deadline) assert.fail(`timed out waiting for ${what}`);
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
}

// Starts a "jai" configuration and waits for the program to end or, with `stopped`, to stop.
async function debugging<T>(file: string, settings: object, read: (session: vscode.DebugSession, messages: Message[]) => Promise<T>, stopped = false): Promise<T> {
  await vscode.window.showTextDocument(vscode.Uri.file(file));
  const messages: Message[] = [];
  let running: vscode.DebugSession | undefined;
  const tracker = vscode.debug.registerDebugAdapterTrackerFactory("jai", {
    createDebugAdapterTracker: (s) => {
      running = s;
      return { onDidSendMessage: (message: Message) => messages.push(message) };
    },
  });
  try {
    // The file is left out: the configuration debugs the one in the editor.
    assert.ok(await vscode.debug.startDebugging(vscode.workspace.workspaceFolders![0], { type: "jai", request: "launch", name: "Debug this file", ...settings }));
    const done = (m: Message) => m.event === (stopped ? "stopped" : "exited") || (m.type === "response" && m.success === false);
    const last = await until("the program", () => messages.find(done));
    assert.notEqual(last.success, false, last.message);
    return await read(running!, messages);
  } finally {
    tracker.dispose();
    await vscode.debug.stopDebugging(running);
  }
}

// What the program of `file` printed.
function launch(file: string, settings: object): Promise<string> {
  return debugging(file, settings, async (_, messages) => messages.filter((m) => m.event === "output").map((m) => m.body?.output ?? "").join(""));
}

function valueAtFirstStop(file: string, name: string): Promise<string> {
  return debugging(
    file,
    {},
    async (running, messages) => {
      const threadId = (messages.find((m) => m.event === "stopped")!.body as { threadId: number }).threadId;
      const frames = await running.customRequest("stackTrace", { threadId, levels: 1 });
      return (await running.customRequest("evaluate", { expression: name, frameId: frames.stackFrames[0].id, context: "watch" })).result;
    },
    true,
  );
}

describe("debugging a jacket project", function () {
  // `jacket debug` debugs programs on Linux and macOS; Windows keeps CodeLLDB.
  let project: string;
  let loose: string;

  before(function () {
    if (process.platform === "win32") this.skip();
    project = mkdtempSync(path.join(tmpdir(), "jai-debug-"));
    writeFileSync(path.join(project, "jacket.toml"), '[project]\nentry = "main.jai"\n');
    writeFileSync(path.join(project, "main.jai"), PROGRAM);
    writeFileSync(path.join(project, "example.jai"), EXAMPLE);
    loose = mkdtempSync(path.join(tmpdir(), "jai-debug-"));
    writeFileSync(path.join(loose, "tool.jai"), EXAMPLE);
    writeFileSync(path.join(project, "settings.jai"), SETTINGS);
    writeFileSync(path.join(loose, "data.txt"), "from the folder");
  });

  after(async () => {
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    for (const folder of [project, loose]) if (folder) rmSync(folder, { recursive: true, force: true });
  });

  it("debugs an example of the project that has its own main", async () => {
    assert.match(await launch(path.join(project, "example.jai"), {}), /the example/);
  });

  it("debugs a file outside any project", async () => {
    assert.match(await launch(path.join(loose, "tool.jai"), {}), /the example/);
  });

  it("gives the program the arguments, environment and working folder of the configuration", async () => {
    const printed = await launch(path.join(project, "settings.jai"), { args: ["one", "two words"], env: { GREETING: "hello" }, cwd: loose });
    assert.match(printed, /args 3\r?\narg one\r?\narg two words\r?\nenv hello\r?\ndata from the folder/);
  });

  it("stops where a condition holds and at a hit count, and prints a log point", async () => {
    const file = path.join(project, "settings.jai");
    // The line inside the loop.
    const line = new vscode.Location(vscode.Uri.file(file), new vscode.Position(SETTINGS.split("\n").findIndex((l) => l.includes("total += it;")), 0));
    for (const [breakpoint, it] of [
      [new vscode.SourceBreakpoint(line, true, "it == 4"), "4"],
      [new vscode.SourceBreakpoint(line, true, undefined, "3"), "3"],
    ] as const) {
      vscode.debug.addBreakpoints([breakpoint]);
      try {
        assert.equal(await valueAtFirstStop(file, "it"), it);
      } finally {
        vscode.debug.removeBreakpoints([breakpoint]);
      }
    }
    const log = new vscode.SourceBreakpoint(line, true, undefined, undefined, "adding {it}");
    vscode.debug.addBreakpoints([log]);
    try {
      assert.match(await launch(file, {}), /adding 1[^]*adding 5[^]*total 15/);
    } finally {
      vscode.debug.removeBreakpoints([log]);
    }
  });

  it("starts jacket debug for F5, stops at a breakpoint and runs to the end", async () => {
    const workspace = vscode.workspace.workspaceFolders![0];
    const file = vscode.Uri.file(path.join(project, "main.jai"));
    await vscode.window.showTextDocument(file);
    const messages: Message[] = [];
    const tracker = vscode.debug.registerDebugAdapterTrackerFactory("jai", {
      createDebugAdapterTracker: () => ({ onDidSendMessage: (message: Message) => messages.push(message) }),
    });
    // The loop's line.
    vscode.debug.addBreakpoints([new vscode.SourceBreakpoint(new vscode.Location(file, new vscode.Position(5, 0)))]);
    try {
      let session: vscode.DebugSession | undefined;
      const started = vscode.debug.onDidStartDebugSession((s) => (session = s));
      // What F5 passes with no launch.json: an empty configuration of the language's debugger.
      assert.ok(await vscode.debug.startDebugging(workspace, { type: "jai", request: "launch", name: "Debug the game" }));
      const running = await until("the session", () => session);
      started.dispose();
      const event = (name: string) => messages.find((m) => m.type === "event" && m.event === name);
      const refused = () => messages.find((m) => m.type === "response" && m.success === false);

      const stop = await until("a stop", () => event("stopped") ?? refused());
      assert.equal(stop.body?.reason, "breakpoint", stop.message);
      const frames = await running.customRequest("stackTrace", { threadId: (stop.body as { threadId?: number }).threadId, levels: 1 });
      assert.equal(frames.stackFrames[0].line, 6);
      const scopes = await running.customRequest("scopes", { frameId: frames.stackFrames[0].id });
      const locals = await running.customRequest("variables", { variablesReference: scopes.scopes[0].variablesReference });
      assert.equal(locals.variables.find((v: { name: string }) => v.name === "total")?.value, "0");

      vscode.debug.removeBreakpoints(vscode.debug.breakpoints);
      await running.customRequest("setBreakpoints", { source: { path: file.fsPath }, breakpoints: [] });
      await running.customRequest("continue", { threadId: (stop.body as { threadId?: number }).threadId });
      const exit = await until("the program to exit", () => event("exited"));
      assert.equal(exit.body?.exitCode, 0);
      const printed = messages.filter((m) => m.event === "output").map((m) => m.body?.output ?? "").join("");
      assert.match(printed, /total 6/);
    } finally {
      vscode.debug.removeBreakpoints(vscode.debug.breakpoints);
      tracker.dispose();
    }
  });
});
