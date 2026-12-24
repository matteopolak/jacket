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

// A "jai" configuration that names no file debugs the one in the editor: what the program printed.
async function run(file: string): Promise<string> {
  await vscode.window.showTextDocument(vscode.Uri.file(file));
  const messages: Message[] = [];
  const tracker = vscode.debug.registerDebugAdapterTrackerFactory("jai", {
    createDebugAdapterTracker: () => ({ onDidSendMessage: (message: Message) => messages.push(message) }),
  });
  try {
    assert.ok(await vscode.debug.startDebugging(vscode.workspace.workspaceFolders![0], { type: "jai", request: "launch", name: "Debug this file" }));
    await until("the program to exit", () => messages.find((m) => m.event === "exited" || (m.type === "response" && m.success === false)));
    return messages.filter((m) => m.event === "output").map((m) => m.body?.output ?? "").join("");
  } finally {
    tracker.dispose();
  }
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
  });

  after(async () => {
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    for (const folder of [project, loose]) if (folder) rmSync(folder, { recursive: true, force: true });
  });

  it("debugs an example of the project that has its own main", async () => {
    assert.match(await run(path.join(project, "example.jai")), /the example/);
  });

  it("debugs a file outside any project", async () => {
    assert.match(await run(path.join(loose, "tool.jai")), /the example/);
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
