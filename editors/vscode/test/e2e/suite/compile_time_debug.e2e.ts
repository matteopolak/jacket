// Debugs the compile-time code of test/e2e/fixture/compile_time.jai through the "jai-compile-time"
// debug type: a real `jaic -debug_compile_time=stdio` runs as the debug adapter (see ../run.ts).
import assert from "node:assert/strict";
import * as path from "node:path";
import * as vscode from "vscode";

const workspace = () => vscode.workspace.workspaceFolders![0];
const file = () => path.join(workspace().uri.fsPath, "compile_time.jai");
/** The line of `sum += i;` in the fixture: the loop body, run once per pass. */
const BODY_LINE = 6;

interface Message {
  type?: string;
  event?: string;
  body?: { reason?: string; output?: string; exitCode?: number };
}

/** What one debug session sent, so a test can wait for a stop or for the compile's output. */
class Recording {
  readonly messages: Message[] = [];
  private sessionId: string | undefined;

  constructor() {
    this.tracker = vscode.debug.registerDebugAdapterTrackerFactory("jai-compile-time", {
      createDebugAdapterTracker: (session) => {
        this.sessionId ??= session.id;
        return {
          onDidSendMessage: (message: Message) => {
            if (session.id === this.sessionId) this.messages.push(message);
          },
        };
      },
    });
  }

  private readonly tracker: vscode.Disposable;

  dispose(): void {
    this.tracker.dispose();
  }

  events(name: string): Message[] {
    return this.messages.filter((m) => m.type === "event" && m.event === name);
  }

  output(): string {
    return this.events("output").map((m) => m.body?.output ?? "").join("");
  }
}

async function until<T>(what: string, read: () => T | undefined, timeout = 60_000): Promise<T> {
  const deadline = Date.now() + timeout;
  for (;;) {
    const value = read();
    if (value !== undefined && value !== false) return value;
    if (Date.now() > deadline) assert.fail(`timed out waiting for ${what}`);
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
}

function breakpoint(line: number, options: { condition?: string; logMessage?: string } = {}): vscode.SourceBreakpoint {
  const location = new vscode.Location(vscode.Uri.file(file()), new vscode.Position(line - 1, 0));
  return new vscode.SourceBreakpoint(location, true, options.condition, undefined, options.logMessage);
}

async function start(configuration: Partial<vscode.DebugConfiguration> & { name: string }): Promise<vscode.DebugSession> {
  const started = new Promise<vscode.DebugSession>((resolve) => {
    const listener = vscode.debug.onDidStartDebugSession((session) => {
      if (session.name === configuration.name) {
        listener.dispose();
        resolve(session);
      }
    });
  });
  assert.ok(await vscode.debug.startDebugging(workspace(), { type: "jai-compile-time", request: "launch", file: file(), ...configuration }));
  return started;
}

/** The innermost frame of the stopped thread: its procedure and 1-based line. */
async function topFrame(session: vscode.DebugSession): Promise<{ name: string; line: number }> {
  const frames = await session.customRequest("stackTrace", { threadId: 1, levels: 1 });
  const frame = frames.stackFrames[0];
  return { name: frame.name, line: frame.line };
}

async function localValue(session: vscode.DebugSession, name: string): Promise<string | undefined> {
  const frames = await session.customRequest("stackTrace", { threadId: 1, levels: 1 });
  const scopes = await session.customRequest("scopes", { frameId: frames.stackFrames[0].id });
  for (const scope of scopes.scopes) {
    const variables = await session.customRequest("variables", { variablesReference: scope.variablesReference });
    const found = variables.variables.find((v: { name: string }) => v.name === name);
    if (found) return found.value;
  }
  return undefined;
}

async function ended(session: vscode.DebugSession): Promise<void> {
  await until("the session to end", () => (vscode.debug.activeDebugSession?.id === session.id ? undefined : true));
}

describe("debugging compile-time code", () => {
  let recording: Recording;

  beforeEach(() => {
    recording = new Recording();
  });

  afterEach(() => {
    vscode.debug.removeBreakpoints(vscode.debug.breakpoints);
    recording.dispose();
  });

  it("stops at a line breakpoint in a #run and finishes the compile after a continue", async () => {
    vscode.debug.addBreakpoints([breakpoint(BODY_LINE)]);
    const session = await start({ name: "Debug compile time (line breakpoint)" });

    await until("a stop", () => recording.events("stopped")[0]);
    assert.equal(recording.events("stopped")[0].body?.reason, "breakpoint");
    assert.deepEqual(await topFrame(session), { name: "total", line: BODY_LINE });
    assert.equal(await localValue(session, "i"), "1");

    // Three more passes through the loop body stop again; remove the breakpoint and continue.
    vscode.debug.removeBreakpoints(vscode.debug.breakpoints);
    await session.customRequest("setBreakpoints", { source: { path: file() }, breakpoints: [] });
    await session.customRequest("continue", { threadId: 1 });
    const exit = await until("the compile to exit", () => recording.events("exited")[0]);
    assert.equal(exit.body?.exitCode, 0);
    await ended(session);
  });

  it("stops only where a conditional breakpoint holds", async () => {
    vscode.debug.addBreakpoints([breakpoint(BODY_LINE, { condition: "i == 3" })]);
    const session = await start({ name: "Debug compile time (condition)" });

    await until("a stop", () => recording.events("stopped")[0]);
    assert.equal(await localValue(session, "i"), "3");
    // The passes for 1 and 2 added to `sum` before this stop; the pass for 3 has not.
    assert.equal(await localValue(session, "sum"), "3");

    await session.customRequest("continue", { threadId: 1 });
    const exit = await until("the compile to exit", () => recording.events("exited")[0]);
    assert.equal(exit.body?.exitCode, 0);
    assert.equal(recording.events("stopped").length, 1, "a condition that holds once stops once");
    await ended(session);
  });

  it("prints a logpoint's message each time the line runs, without stopping", async () => {
    vscode.debug.addBreakpoints([breakpoint(BODY_LINE, { logMessage: "pass" })]);
    const session = await start({ name: "Debug compile time (logpoint)" });

    const exit = await until("the compile to exit", () => recording.events("exited")[0]);
    assert.equal(exit.body?.exitCode, 0);
    assert.equal(recording.events("stopped").length, 0);
    assert.equal(recording.output().split("pass\n").length - 1, 4);
    await ended(session);
  });

  it("starts the configuration a finished session names in followWith", async () => {
    const names: string[] = [];
    const listener = vscode.debug.onDidStartDebugSession((session) => names.push(session.name));
    try {
      assert.ok(await vscode.debug.startDebugging(workspace(), "Compile time, then the next"));
      await until("the follow-on session", () => (names.includes("The next one") ? true : undefined));
      assert.deepEqual(names.slice(0, 2), ["Compile time, then the next", "The next one"]);
    } finally {
      listener.dispose();
    }
  });

  it("starts from the Debug Compile-Time Code command with no launch.json entry", async () => {
    await vscode.window.showTextDocument(vscode.Uri.file(file()));
    const started = new Promise<vscode.DebugSession>((resolve) => {
      const listener = vscode.debug.onDidStartDebugSession((session) => {
        listener.dispose();
        resolve(session);
      });
    });
    await vscode.commands.executeCommand("jacket.debugCompileTime");
    const session = await started;
    assert.equal(session.type, "jai-compile-time");
    assert.equal(session.name, "Debug compile time of compile_time.jai");
    const exit = await until("the compile to exit", () => recording.events("exited")[0]);
    assert.equal(exit.body?.exitCode, 0);
    await ended(session);
  });

  it("names the open file when a configuration has a type but no file", async () => {
    await vscode.window.showTextDocument(vscode.Uri.file(file()));
    const session = await start({ name: "Debug compile time (open file)", file: undefined });
    assert.equal(session.configuration.file, file());
    await until("the compile to exit", () => recording.events("exited")[0]);
    await ended(session);
  });

  it("stops in the code an #insert generated, in the document the editor shows for it", async () => {
    const source = vscode.Uri.file(path.join(workspace().uri.fsPath, "generated_code.jai"));
    await vscode.window.showTextDocument(source);
    // Once the compile has made the text, a lens over the `#insert` on line 9 offers it.
    let lenses: vscode.CodeLens[] = [];
    await until("a lens over the #insert", () => {
      void Promise.resolve(vscode.commands.executeCommand<vscode.CodeLens[]>("vscode.executeCodeLensProvider", source)).then((found) => (lenses = found ?? []));
      return lenses.some((l) => /Show generated code \(2 lines\)/.test(l.command?.title ?? "")) ? true : undefined;
    });
    await vscode.commands.executeCommand("jai.showExpansionBeside", { uri: source.toString(), position: { line: 8, character: 4 } });
    await until("the generated document", () => vscode.workspace.textDocuments.find((d) => d.uri.scheme === "jai-expansion"));
    const generated = vscode.workspace.textDocuments.find((d) => d.uri.scheme === "jai-expansion")!;
    assert.equal(generated.getText(), "a := 10;\nb := a + 1;\n");

    // A breakpoint on its second line is set in the document, like in any other.
    vscode.debug.addBreakpoints([new vscode.SourceBreakpoint(new vscode.Location(generated.uri, new vscode.Position(1, 0)))]);
    const session = await start({ name: "Debug compile time (generated code)", file: source.fsPath });

    await until("a stop", () => recording.events("stopped")[0]);
    const frames = await session.customRequest("stackTrace", { threadId: 1, levels: 1 });
    assert.equal(frames.stackFrames[0].line, 2);
    assert.equal(vscode.Uri.parse(frames.stackFrames[0].source.path).toString(), generated.uri.toString());

    vscode.debug.removeBreakpoints(vscode.debug.breakpoints);
    await session.customRequest("continue", { threadId: 1 });
    await until("the compile to exit", () => recording.events("exited")[0]);
    await ended(session);
  });
});
