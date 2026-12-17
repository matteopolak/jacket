// Runs inside VS Code's extension host, against a real jailsp (see ../run.ts).
import assert from "node:assert/strict";
import * as path from "node:path";
import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";

const workspace = () => vscode.workspace.workspaceFolders![0].uri.fsPath;

async function open(name: string): Promise<vscode.TextDocument> {
  const document = await vscode.workspace.openTextDocument(path.join(workspace(), name));
  await vscode.window.showTextDocument(document);
  return document;
}

/** Waits until `predicate` holds for the document's diagnostics. */
async function diagnostics(document: vscode.TextDocument, predicate: (d: vscode.Diagnostic[]) => boolean, timeout = 60_000): Promise<vscode.Diagnostic[]> {
  const deadline = Date.now() + timeout;
  for (;;) {
    const current = vscode.languages.getDiagnostics(document.uri);
    if (predicate(current)) return current;
    if (Date.now() > deadline) {
      assert.fail(`timed out waiting for diagnostics on ${path.basename(document.fileName)}; have ${JSON.stringify(current.map((d) => [d.source, d.code, d.message]))}`);
    }
    await new Promise((resolve) => setTimeout(resolve, 200));
  }
}

// Runs a command again when VS Code cancels it, which it does when the document or the
// server state changes while the request is in flight (e.g. right after opening a file).
async function retrying<T>(name: string, ...args: unknown[]): Promise<T> {
  for (let attempt = 1; ; attempt++) {
    try {
      return await vscode.commands.executeCommand<T>(name, ...args);
    } catch (error) {
      if (attempt >= 5 || !(error instanceof Error) || error.name !== "Canceled") throw error;
      await new Promise((resolve) => setTimeout(resolve, 500));
    }
  }
}

/** Polls `read` until `accept` takes its result, or fails after `timeout` saying what it waited for. */
async function eventually<T>(what: string, read: () => Promise<T> | T, accept: (value: T) => boolean, timeout = 5_000): Promise<T> {
  const deadline = Date.now() + timeout;
  for (;;) {
    const value = await read();
    if (accept(value)) return value;
    if (Date.now() > deadline) assert.fail(`timed out waiting for ${what}; last saw ${JSON.stringify(value)}`);
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
}

const errorsOf = (document: vscode.TextDocument) => vscode.languages.getDiagnostics(document.uri).filter((d) => d.severity === vscode.DiagnosticSeverity.Error);

async function replaceText(document: vscode.TextDocument, from: string, to: string): Promise<void> {
  const start = document.positionAt(document.getText().indexOf(from));
  const edit = new vscode.WorkspaceEdit();
  edit.replace(document.uri, new vscode.Range(start, start.translate(0, from.length)), to);
  assert.ok(await vscode.workspace.applyEdit(edit));
}

async function hintLabels(document: vscode.TextDocument): Promise<string[]> {
  const hints = await retrying<vscode.InlayHint[]>("vscode.executeInlayHintProvider", document.uri, new vscode.Range(0, 0, document.lineCount, 0));
  return (hints ?? []).map((h) => (typeof h.label === "string" ? h.label : h.label.map((p) => p.value).join("")));
}

const labelOf = (item: vscode.CompletionItem) => (typeof item.label === "string" ? item.label : item.label.label);

describe("Jai extension", () => {
  let api: { client(): LanguageClient | undefined };

  before(async () => {
    const extension = vscode.extensions.getExtension("matteopolak.jacket");
    assert.ok(extension, "the extension is installed");
    await open("broken.jai");
    api = await extension.activate();
    const deadline = Date.now() + 30_000;
    while (!api.client()?.isRunning()) {
      if (Date.now() > deadline) assert.fail("jailsp did not start");
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
  });

  it("registers the commands", async () => {
    const commands = await vscode.commands.getCommands(true);
    for (const command of ["jacket.restartServer", "jacket.runFile", "jacket.buildFile", "jacket.checkFile", "jacket.downloadToolchain"]) {
      assert.ok(commands.includes(command), command);
    }
  });

  it("shows jaic's errors as diagnostics", async () => {
    const document = await open("broken.jai");
    const found = await diagnostics(document, (d) => d.some((x) => x.severity === vscode.DiagnosticSeverity.Error));
    const error = found.find((x) => x.severity === vscode.DiagnosticSeverity.Error)!;
    assert.equal(error.range.start.line, 1, JSON.stringify(found.map((d) => d.message)));
  });

  it("shows jailint findings and fixes them all with source.fixAll.jailint", async () => {
    const document = await open("lint.jai");
    const found = await diagnostics(document, (d) => d.some((x) => x.source === "jailint"));
    const lint = found.find((x) => x.source === "jailint")!;
    const code = typeof lint.code === "object" ? lint.code.value : lint.code;
    assert.equal(code, "bool_comparison");

    const actions = await retrying<vscode.CodeAction[]>(
      "vscode.executeCodeActionProvider",
      document.uri,
      new vscode.Range(0, 0, document.lineCount, 0),
      "source.fixAll.jailint",
    );
    const fixAll = actions.find((a) => a.kind?.value === "source.fixAll.jailint");
    assert.ok(fixAll?.edit, `a fix-all action with an edit; got ${actions.map((a) => a.title)}`);
    assert.ok(await vscode.workspace.applyEdit(fixAll.edit));
    assert.match(document.getText(), /if ready print/);
    await vscode.commands.executeCommand("workbench.action.files.revert");
  });

  it("applies jacket.toml lint edits on save", async () => {
    const lint = await open("lint.jai");
    await diagnostics(lint, (d) => d.some((x) => x.source === "jailint"));
    const settings = await open("jacket.toml");
    const original = settings.getText();
    assert.equal(settings.languageId, "toml");
    const edit = new vscode.WorkspaceEdit();
    edit.insert(settings.uri, new vscode.Position(1, 0), 'bool_comparison = "allow"\n');
    assert.ok(await vscode.workspace.applyEdit(edit));
    assert.ok(vscode.languages.getDiagnostics(lint.uri).some((x) => x.source === "jailint"));
    assert.ok(await settings.save());
    await open("lint.jai");
    await diagnostics(lint, (d) => !d.some((x) => x.source === "jailint"));
    await open("jacket.toml");
    const restore = new vscode.WorkspaceEdit();
    restore.replace(settings.uri, new vscode.Range(settings.positionAt(0), settings.positionAt(settings.getText().length)), original);
    assert.ok(await vscode.workspace.applyEdit(restore));
    assert.ok(await settings.save());
    await vscode.commands.executeCommand("workbench.action.closeActiveEditor");
  });

  it("completes a name from a module the file does not import, adding the #import", async () => {
    const document = await open("auto-import.jai");
    // Until the server's idle warm-up has read the module indexes, its list has no auto imports
    // and is marked incomplete, so an editor asks again as the word grows. VS Code's command
    // merges every provider's list and drops that flag, so ask the server until it offers the
    // import. The server warms up only once input has been quiet for a while, so the pauses
    // between requests grow like a typist's would.
    const client = api.client();
    assert.ok(client);
    type Item = { label: string; additionalTextEdits?: unknown[] };
    const request = { textDocument: { uri: document.uri.toString() }, position: { line: 1, character: 8 } };
    for (let started = Date.now(), pause = 100; ; pause = Math.min(pause * 2, 2_000)) {
      const answer = await client.sendRequest<{ items: Item[] } | Item[]>("textDocument/completion", request);
      const items = Array.isArray(answer) ? answer : answer.items;
      if (items.some((item) => item.label === "print" && item.additionalTextEdits?.length)) break;
      assert.ok(Date.now() - started < 60_000, "the server never offered to import print");
      await new Promise((resolve) => setTimeout(resolve, pause));
    }
    const list = await vscode.commands.executeCommand<vscode.CompletionList>("vscode.executeCompletionItemProvider", document.uri, new vscode.Position(1, 8));
    const print = list.items.find((item) => labelOf(item) === "print" && item.additionalTextEdits?.length);
    assert.ok(print, JSON.stringify(list.items.slice(0, 20).map(labelOf)));
    assert.equal(typeof print.label === "object" ? print.label.description : undefined, "Basic");
    const edit = print.additionalTextEdits![0];
    assert.equal(edit.newText, '#import "Basic";\n\n');
    assert.equal(edit.range.start.line, 0);
  });

  it("provides semantic tokens", async () => {
    const document = await open("lint.jai");
    const tokens = await vscode.commands.executeCommand<vscode.SemanticTokens>("vscode.provideDocumentSemanticTokens", document.uri);
    assert.ok(tokens && tokens.data.length > 0);
  });

  it("formats with jaifmt and applies the edit", async () => {
    const document = await open("unformatted.jai");
    const edits = await vscode.commands.executeCommand<vscode.TextEdit[]>("vscode.executeFormatDocumentProvider", document.uri, {
      tabSize: 4,
      insertSpaces: true,
    });
    assert.ok(edits && edits.length > 0, "the formatter changed something");
    const edit = new vscode.WorkspaceEdit();
    edit.set(document.uri, edits);
    assert.ok(await vscode.workspace.applyEdit(edit));
    assert.equal(document.getText(), "main :: () {\n    x := 1;\n    bump(*x);\n}\n\nbump :: (x: *int) {\n    x.* += 1;\n}\n");
    await vscode.commands.executeCommand("workbench.action.files.revert");
  });

  it("formats a selection through the server", async () => {
    const document = await open("unformatted.jai");
    // Two untidy statements; only the first is selected.
    const mess = new vscode.WorkspaceEdit();
    mess.replace(document.uri, document.lineAt(1).range, "x:=1;");
    mess.replace(document.uri, document.lineAt(6).range, "x.*+=1;");
    assert.ok(await vscode.workspace.applyEdit(mess));
    const edits = await vscode.commands.executeCommand<vscode.TextEdit[]>("vscode.executeFormatRangeProvider", document.uri, new vscode.Range(1, 0, 1, 3), {
      tabSize: 4,
      insertSpaces: true,
    });
    assert.ok(edits && edits.length > 0, "the server formats the selection");
    const fix = new vscode.WorkspaceEdit();
    fix.set(document.uri, edits);
    assert.ok(await vscode.workspace.applyEdit(fix));
    assert.equal(document.lineAt(1).text, "    x := 1;");
    assert.equal(document.lineAt(6).text, "x.*+=1;", "the other statement is left alone");
    await vscode.commands.executeCommand("workbench.action.files.revert");
  });

  it("leaves files jacket.toml ignores alone", async () => {
    const document = await open(path.join("sub", "ignored.jai"));
    const edits = await vscode.commands.executeCommand<vscode.TextEdit[]>("vscode.executeFormatDocumentProvider", document.uri, {
      tabSize: 4,
      insertSpaces: true,
    });
    assert.equal(edits?.length ?? 0, 0);
  });

  it("highlights with the TextMate grammar", async () => {
    const document = await open("broken.jai");
    assert.equal(document.languageId, "jai");
  });

  it("highlights a language-tagged here-string body with that language's grammar", async () => {
    // VS Code's own grammars (SQL, Python) and the bundled WGSL one, as the editor applies them.
    const file = vscode.Uri.file(path.join(workspace(), "here-strings.jai"));
    const tokens = await vscode.commands.executeCommand<{ c: string; t: string }[]>("_workbench.captureSyntaxTokens", file);
    const scopes = (text: string) => tokens.find((token) => token.c === text)?.t ?? `no token ${text}`;
    assert.match(scopes("SELECT"), /meta\.embedded\.block\.sql .*keyword\.other\.DML\.sql/);
    assert.match(scopes("def"), /meta\.embedded\.block\.python .*storage\.type\.function\.python/);
    assert.match(scopes("vertex"), /meta\.embedded\.block\.wgsl .*entity\.name\.function\.decorator\.wgsl/);
    assert.match(scopes("plain text"), /string\.unquoted\.here-string\.body\.jai/);
    assert.doesNotMatch(scopes("after"), /here-string/);
  });

  it("offers refactorings", async () => {
    const document = await open("refactor.jai");
    const line = document.lineAt(5).text;
    const from = line.indexOf("leaf(n)");
    const actions = await vscode.commands.executeCommand<vscode.CodeAction[]>(
      "vscode.executeCodeActionProvider",
      document.uri,
      new vscode.Range(5, from, 5, from + "leaf(n)".length),
      "refactor.extract",
    );
    const extract = actions.find((a) => a.title === "Extract into variable");
    assert.ok(extract?.edit, `an extract action with an edit; got ${actions.map((a) => a.title)}`);
    assert.ok(await vscode.workspace.applyEdit(extract.edit));
    assert.match(document.getText(), /leaf2 := leaf\(n\);\n    doubled := leaf2 \* 2;/);
    await vscode.commands.executeCommand("workbench.action.files.revert");
  });

  it("shows the call hierarchy", async () => {
    const document = await open("refactor.jai");
    // The preceding test reverted an edit. A diagnostics pull checks this exact text;
    // navigation otherwise uses the last snapshot while the background check is pending.
    await api.client()!.sendRequest("textDocument/diagnostic", { textDocument: { uri: document.uri.toString() } });
    const items = await vscode.commands.executeCommand<vscode.CallHierarchyItem[]>("vscode.prepareCallHierarchy", document.uri, new vscode.Position(0, 1));
    assert.equal(items?.[0]?.name, "leaf");
    const incoming = await vscode.commands.executeCommand<vscode.CallHierarchyIncomingCall[]>("vscode.provideIncomingCalls", items[0]);
    assert.deepEqual(incoming.map((c) => c.from.name), ["middle"]);
    assert.equal(incoming[0].fromRanges.length, 2);
    const middle = await vscode.commands.executeCommand<vscode.CallHierarchyItem[]>("vscode.prepareCallHierarchy", document.uri, new vscode.Position(4, 1));
    const outgoing = await vscode.commands.executeCommand<vscode.CallHierarchyOutgoingCall[]>("vscode.provideOutgoingCalls", middle[0]);
    assert.deepEqual(outgoing.map((c) => c.to.name), ["leaf"]);
  });

  it("expands the selection", async () => {
    const document = await open("refactor.jai");
    const from = document.lineAt(5).text.indexOf("leaf") + 1;
    const [selection] = await vscode.commands.executeCommand<vscode.SelectionRange[]>("vscode.executeSelectionRangeProvider", document.uri, [new vscode.Position(5, from)]);
    assert.equal(document.getText(selection.range), "leaf");
    assert.equal(document.getText(selection.parent!.range), "leaf(n)");
  });

  it("applies live settings without restarting the server", async () => {
    const document = await open("refactor.jai");
    const config = vscode.workspace.getConfiguration("jai");
    const previous = config.inspect<number>("inlayHints.closingBraceMinLines")?.workspaceValue;
    const current = api.client()!;
    try {
      for (const lines of [1, 0]) {
        await config.update("inlayHints.closingBraceMinLines", lines, vscode.ConfigurationTarget.Workspace);
        const deadline = Date.now() + 10_000;
        for (;;) {
          const hints = await current.sendRequest<Array<{ label: string }>>("textDocument/inlayHint", {
            textDocument: { uri: document.uri.toString() },
            range: { start: { line: 0, character: 0 }, end: document.positionAt(document.getText().length) },
          });
          if (hints.some((hint) => hint.label === "// middle") === (lines === 1)) break;
          if (Date.now() > deadline) assert.fail("live settings were not applied");
          await new Promise((resolve) => setTimeout(resolve, 100));
        }
        assert.equal(api.client(), current);
      }
    } finally {
      await config.update("inlayHints.closingBraceMinLines", previous, vscode.ConfigurationTarget.Workspace);
    }
  });

  it("changes server settings without notifying a stopped client", async () => {
    const config = vscode.workspace.getConfiguration("jai");
    const previous = config.inspect<string>("stdlib.prelude")?.workspaceValue;
    const old = api.client()!;
    const errors: string[] = [];
    const report = old.error.bind(old);
    old.error = (message, ...args) => {
      errors.push(message);
      report(message, ...args);
    };
    try {
      await config.update("stdlib.prelude", "prelude/module.jai", vscode.ConfigurationTarget.Workspace);
      const deadline = Date.now() + 30_000;
      while (api.client() === old || !api.client()?.isRunning()) {
        if (Date.now() > deadline) assert.fail("settings change did not restart jailsp");
        await new Promise((resolve) => setTimeout(resolve, 100));
      }
      assert.deepEqual(errors.filter((message) => message.startsWith("Sending notification workspace/didChangeConfiguration failed")), [], "the outgoing client must not receive configuration notifications");
      const document = await open("broken.jai");
      await diagnostics(document, (d) => d.length > 0);
    } finally {
      await config.update("stdlib.prelude", previous, vscode.ConfigurationTarget.Workspace);
      await vscode.commands.executeCommand("jacket.restartServer");
    }
  });

  it("clears a diagnostic when an unsaved edit is undone", async () => {
    const document = await open("live_lib.jai");
    await eventually("a clean file", () => errorsOf(document), (e) => e.length === 0, 60_000);
    // One character at a time, as typing does; the second round puts the letter back before the
    // first check can have finished.
    for (const pause of [2_000, 50]) {
      const letter = new vscode.Position(3, "    return value".length - 1);
      const editor = vscode.window.activeTextEditor!;
      assert.ok(await editor.edit((b) => b.delete(new vscode.Range(letter, letter.translate(0, 1)))));
      assert.ok(document.isDirty);
      if (pause > 100) await diagnostics(document, (d) => d.some((x) => x.severity === vscode.DiagnosticSeverity.Error));
      else await new Promise((resolve) => setTimeout(resolve, pause));
      assert.ok(await editor.edit((b) => b.insert(letter, "e")));
      assert.equal(document.lineAt(3).text, "    return value;");
      await eventually("the error to clear", () => errorsOf(document).map((d) => d.message), (m) => m.length === 0);
    }
    await vscode.commands.executeCommand("workbench.action.files.revert");
  });

  it("updates another open file's hints and diagnostics after an unsaved edit", async () => {
    const lib = await open("live_lib.jai");
    const main = await open("live_main.jai");
    await eventually("an s64 hint in the entry file", () => hintLabels(main), (l) => l.some((x) => x.includes("s64")), 60_000);
    await eventually("a clean entry file", () => errorsOf(main), (e) => e.length === 0, 60_000);
    await vscode.window.showTextDocument(lib);
    try {
      await replaceText(lib, "-> int", "-> string");
      await eventually("a string hint in the other file", () => hintLabels(main), (l) => l.some((x) => x.includes("string")));
      await eventually("an error in the other file", () => errorsOf(main).length, (n) => n > 0);
      await replaceText(lib, "-> string", "-> int");
      await eventually("an s64 hint in the other file again", () => hintLabels(main), (l) => l.some((x) => x.includes("s64")) && !l.some((x) => x.includes("string")));
      await eventually("the other file's error to clear", () => errorsOf(main).length, (n) => n === 0);
    } finally {
      await vscode.window.showTextDocument(lib);
      await vscode.commands.executeCommand("workbench.action.files.revert");
    }
  });

  it("serializes overlapping language server restarts", async () => {
    await Promise.all(Array.from({ length: 3 }, () => vscode.commands.executeCommand("jacket.restartServer")));
    assert.ok(api.client()?.isRunning());
    const document = await open("broken.jai");
    await diagnostics(document, (d) => d.length > 0);
  });
});
