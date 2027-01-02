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

const CHECKS = `#import "Basic";

Node :: struct {
    value: int;
}

double :: (x: int) -> int #expand {
    y := x * 2;
    return y;
}

main :: () {
    kind := get_command_line_arguments()[1];
    numbers := int.[10, 20, 30];
    total := double(numbers[1]);
    #insert "total += 2;";

    if kind == "bounds" {
        index := 7;
        total += numbers[index];
    } else if kind == "null" {
        node: *Node;
        total += node.value;
    } else if kind == "cast" {
        small := cast(s8) (total + 100);
        total += small;
    }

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
    writeFileSync(path.join(project, "checks.jai"), CHECKS);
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

  for (const [kind, message] of [
    ["bounds", /array bounds check failed: index 7/],
    ["null", /null/],
    ["cast", /to `s8` overflows/],
  ] as const) {
    it(`stops at a failed ${kind} check with its message, on the line that failed`, async () => {
      const file = path.join(project, "checks.jai");
      await debugging(
        file,
        { args: [kind] },
        async (running, messages) => {
          const stop = messages.find((m) => m.event === "stopped")!.body as { reason: string; text?: string; threadId: number };
          assert.equal(stop.reason, "exception");
          assert.match(stop.text ?? "", message);
          const frames = await running.customRequest("stackTrace", { threadId: stop.threadId, levels: 1 });
          assert.equal(frames.stackFrames[0].name, "main");
          assert.equal(frames.stackFrames[0].source.path, file);
        },
        true,
      );
    });
  }

  it("answers hover, watch and debug console expressions, and steps through a macro and inserted code", async () => {
    const file = path.join(project, "checks.jai");
    const lines = CHECKS.split("\n");
    const at = (text: string) => lines.findIndex((l) => l.includes(text));
    const breakpoint = new vscode.SourceBreakpoint(new vscode.Location(vscode.Uri.file(file), new vscode.Position(at("total := double"), 0)));
    vscode.debug.addBreakpoints([breakpoint]);
    try {
      await debugging(
        file,
        { args: ["none"] },
        async (running, messages) => {
          const stops = () => messages.filter((m) => m.event === "stopped");
          const threadId = (stops()[0].body as { threadId: number }).threadId;
          const top = async () => (await running.customRequest("stackTrace", { threadId, levels: 1 })).stackFrames[0];
          const frameId = (await top()).id;
          for (const [context, expression, result] of [
            ["hover", "numbers[1]", "20"],
            ["watch", "numbers[0] + numbers[2] * 2", "70"],
            ["repl", "cast(u8) numbers[2] == 30", "true"],
          ] as const) {
            assert.equal((await running.customRequest("evaluate", { expression, context, frameId })).result, result, expression);
          }
          const visited: number[] = [];
          while (visited.at(-1) !== at('#insert "') + 1 && visited.length < 10) {
            const before = stops().length;
            await running.customRequest("stepIn", { threadId });
            await until("the step", () => (stops().length > before ? true : undefined));
            visited.push((await top()).line);
          }
          // Into the macro's body, back, then the inserted statement's line.
          assert.ok(visited.includes(at("y := x * 2") + 1), `${visited}`);
          assert.equal(visited.at(-1), at('#insert "') + 1, `${visited}`);
        },
        true,
      );
    } finally {
      vscode.debug.removeBreakpoints([breakpoint]);
    }
  });

  it("debugs one test from its Debug test lens", async () => {
    const source = '#import "Extensions/Testing";\n\nfirst :: (t: *Test) {} @Test\n\nsecond :: (t: *Test) {\n    total := 42;\n    expect(total == 42);\n} @Test\n';
    const file = vscode.Uri.file(path.join(project, "lensed.jai"));
    writeFileSync(file.fsPath, source);
    await vscode.window.showTextDocument(file);
    const breakpoint = new vscode.SourceBreakpoint(new vscode.Location(file, new vscode.Position(6, 0)));
    vscode.debug.addBreakpoints([breakpoint]);
    const messages: Message[] = [];
    let running: vscode.DebugSession | undefined;
    const tracker = vscode.debug.registerDebugAdapterTrackerFactory("jai", {
      createDebugAdapterTracker: (session) => {
        running = session;
        return { onDidSendMessage: (message: Message) => messages.push(message) };
      },
    });
    try {
      const deadline = Date.now() + 60_000;
      let lens: vscode.Command | undefined;
      while (!lens) {
        assert.ok(Date.now() < deadline, "no Debug test lens");
        const lenses = await vscode.commands.executeCommand<vscode.CodeLens[]>("vscode.executeCodeLensProvider", file, 100);
        lens = lenses.find((l) => l.command?.command === "jai.debugTest" && (l.command.arguments?.[0] as { name?: string } | undefined)?.name === "second")?.command;
        if (!lens) await new Promise((resolve) => setTimeout(resolve, 100));
      }
      await vscode.commands.executeCommand(lens.command, ...(lens.arguments ?? []));
      const stop = await until("a stop", () => messages.find((m) => m.event === "stopped" || m.event === "exited" || (m.type === "response" && m.success === false)));
      assert.equal(stop.event, "stopped", stop.message);
      const threadId = (stop.body as { threadId: number }).threadId;
      const frames = await running!.customRequest("stackTrace", { threadId, levels: 1 });
      assert.equal(frames.stackFrames[0].name, "second");
      const total = await running!.customRequest("evaluate", { expression: "total", frameId: frames.stackFrames[0].id, context: "watch" });
      assert.equal(total.result, "42");
    } finally {
      tracker.dispose();
      vscode.debug.removeBreakpoints([breakpoint]);
      await vscode.debug.stopDebugging(running);
    }
  });

  it("builds what is on disk again when the session is restarted", async () => {
    const file = path.join(project, "restarted.jai");
    writeFileSync(file, '#import "Basic";\n\nmain :: () {\n    answer := 41;\n    print("%\\n", answer);\n}\n');
    const line = new vscode.Location(vscode.Uri.file(file), new vscode.Position(4, 0));
    const breakpoint = new vscode.SourceBreakpoint(line);
    vscode.debug.addBreakpoints([breakpoint]);
    const answers: string[] = [];
    const tracker = vscode.debug.registerDebugAdapterTrackerFactory("jai", {
      createDebugAdapterTracker: (session) => ({
        onDidSendMessage: (message: Message) => {
          if (message.event !== "stopped") return;
          const threadId = (message.body as { threadId: number }).threadId;
          void session.customRequest("stackTrace", { threadId, levels: 1 }).then(async (frames) => {
            const found = await session.customRequest("evaluate", { expression: "answer", frameId: frames.stackFrames[0].id, context: "watch" });
            answers.push(found.result);
          });
        },
      }),
    });
    try {
      await debugging(
        file,
        {},
        async () => {
          await until("the first value", () => answers[0]);
          writeFileSync(file, '#import "Basic";\n\nmain :: () {\n    answer := 42;\n    print("%\\n", answer);\n}\n');
          await vscode.commands.executeCommand("workbench.action.debug.restart");
          await until("the value after the restart", () => answers[1]);
          assert.deepEqual(answers, ["41", "42"]);
        },
        true,
      );
    } finally {
      tracker.dispose();
      vscode.debug.removeBreakpoints([breakpoint]);
      await vscode.debug.stopDebugging();
    }
  });

  it("answers the editor with the reason when the lldb-dap it is told to use is not there", async () => {
    await vscode.window.showTextDocument(vscode.Uri.file(path.join(project, "main.jai")));
    const messages: Message[] = [];
    const tracker = vscode.debug.registerDebugAdapterTrackerFactory("jai", {
      createDebugAdapterTracker: () => ({ onDidSendMessage: (message: Message) => messages.push(message) }),
    });
    // The adapter is started with the extension host's environment.
    process.env.JACKET_LLDB_DAP = path.join(loose, "lldb-dap");
    try {
      void vscode.debug.startDebugging(vscode.workspace.workspaceFolders![0], { type: "jai", request: "launch", name: "Debug without lldb-dap" });
      const refused = await until("the refusal", () => messages.find((m) => m.type === "response" && m.success === false));
      assert.match(refused.message ?? "", /JACKET_LLDB_DAP names `.*lldb-dap`, which is not a file/);
    } finally {
      delete process.env.JACKET_LLDB_DAP;
      tracker.dispose();
      await vscode.debug.stopDebugging();
    }
  });

  it("debugs the program from the Debug lens above its main", async () => {
    const file = vscode.Uri.file(path.join(loose, "tool.jai"));
    await vscode.window.showTextDocument(file);
    const deadline = Date.now() + 60_000;
    let lens: vscode.Command | undefined;
    // The lenses come once the language server has checked the file.
    while (!lens) {
      assert.ok(Date.now() < deadline, "no Debug lens");
      const lenses = await vscode.commands.executeCommand<vscode.CodeLens[]>("vscode.executeCodeLensProvider", file, 100);
      lens = lenses.find((l) => l.command?.command === "jai.debugProgram")?.command;
      if (!lens) await new Promise((resolve) => setTimeout(resolve, 100));
    }
    const messages: Message[] = [];
    const tracker = vscode.debug.registerDebugAdapterTrackerFactory("jai", {
      createDebugAdapterTracker: () => ({ onDidSendMessage: (message: Message) => messages.push(message) }),
    });
    try {
      await vscode.commands.executeCommand(lens.command, ...(lens.arguments ?? []));
      await until("the program to exit", () => messages.find((m) => m.event === "exited"));
      assert.match(messages.map((m) => m.body?.output ?? "").join(""), /the example/);
    } finally {
      tracker.dispose();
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
