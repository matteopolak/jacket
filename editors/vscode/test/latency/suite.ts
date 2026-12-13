// Runs inside VS Code's extension host (see ./run.ts): types in a procedure body of a generated
// workspace and times, from each edit, how long until VS Code has what an editor shows.
import * as fs from "node:fs";
import * as vscode from "vscode";

/** What tools/bench/lsp_workspace.py prints: the files and positions the session works at. */
interface Layout {
  document: string;
  other: string | null;
  bodyLine: number;
  digitColumn: number;
  localLine: number;
  callLine: number;
  picks: { hover: Position; call: Position | null; member: Position | null };
}
interface Position {
  line: number;
  character: number;
}

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
const now = () => performance.now();

/** Applies one edit to `document` and resolves once VS Code has changed its text. */
async function replace(document: vscode.TextDocument, range: vscode.Range, text: string): Promise<void> {
  const edit = new vscode.WorkspaceEdit();
  edit.replace(document.uri, range, text);
  if (!(await vscode.workspace.applyEdit(edit))) throw new Error("VS Code refused an edit");
}

const around = (line: number, spread = 40) => new vscode.Range(Math.max(line - spread, 0), 0, line + spread, 0);
const at = (p: Position) => new vscode.Position(p.line, p.character);

const labelOf = (hint: vscode.InlayHint) => (typeof hint.label === "string" ? hint.label : hint.label.map((part) => part.value).join(""));

export async function run(): Promise<void> {
  const layout: Layout = JSON.parse(process.env.JACKET_LATENCY_LAYOUT!);
  const keys = Number(process.env.JACKET_LATENCY_KEYS ?? 20);
  const rounds = Number(process.env.JACKET_LATENCY_ROUNDS ?? 6);
  const times = new Map<string, number[]>();
  const record = (action: string, ms: number) => times.set(action, [...(times.get(action) ?? []), ms]);

  const extension = vscode.extensions.getExtension("matteopolak.jacket")!;
  const api: { client(): { isRunning(): boolean } | undefined } = await extension.activate();
  const document = await vscode.workspace.openTextDocument(layout.document);
  await vscode.window.showTextDocument(document);
  const uri = document.uri;

  const hintsOf = async (line: number): Promise<string> => {
    const hints = await vscode.commands.executeCommand<vscode.InlayHint[]>("vscode.executeInlayHintProvider", uri, new vscode.Range(line, 0, line + 1, 0));
    return (hints ?? []).map(labelOf).join(" ");
  };
  /** Polls the inlay hints of `line` until they show `want`; milliseconds from `start`. */
  const untilHint = async (line: number, want: string, start: number, timeout = 60_000): Promise<number> => {
    while (!(await hintsOf(line)).includes(want)) {
      if (now() - start > timeout) throw new Error(`no ${want} hint on line ${line + 1} within ${timeout / 1000} s`);
    }
    return now() - start;
  };

  // Opening: until the hint of the probe local shows its type.
  const opened = now();
  while (!api.client()?.isRunning()) {
    if (now() - opened > 60_000) throw new Error("jailsp did not start (see the Jai output channel; JAIC_STDLIB must name the stdlib)");
    await sleep(50);
  }
  record("open", await untilHint(layout.localLine, "s64", opened, 600_000));
  if (layout.other) {
    const other = await vscode.workspace.openTextDocument(layout.other);
    await vscode.window.showTextDocument(other, { preview: false });
    await vscode.window.showTextDocument(document);
  }
  await sleep(5_000);

  // Each action is asked after its own keystroke, timed from the start of the edit: a digit typed into
  // a body and taken out again.
  const row = layout.bodyLine;
  const column = layout.digitColumn;
  const typeKey = async (n: number) => {
    const typed = n % 2 === 0;
    const range = typed ? new vscode.Range(row, column, row, column) : new vscode.Range(row, column, row, column + 1);
    await replace(document, range, typed ? "1" : "");
  };
  const hover = at(layout.picks.hover);
  const keystroke: Record<string, () => Thenable<unknown>> = {
    "keystroke hints": () => vscode.commands.executeCommand("vscode.executeInlayHintProvider", uri, around(row)),
    "keystroke tokens": () => vscode.commands.executeCommand("vscode.provideDocumentRangeSemanticTokens", uri, around(row)),
    "keystroke hover": () => vscode.commands.executeCommand("vscode.executeHoverProvider", uri, hover),
    "keystroke definition": () => vscode.commands.executeCommand("vscode.executeDefinitionProvider", uri, hover),
    "keystroke highlight": () => vscode.commands.executeCommand("vscode.executeDocumentHighlights", uri, hover),
    "keystroke symbols": () => vscode.commands.executeCommand("vscode.executeDocumentSymbolProvider", uri),
  };
  for (const [action, ask] of Object.entries(keystroke)) {
    for (let n = 0; n < keys; n++) {
      const start = now();
      await typeKey(n);
      await ask();
      record(action, now() - start);
    }
    if (keys % 2 === 1) await typeKey(1);
  }
  // The edit alone, as the editor waits for it.
  for (let n = 0; n < keys; n++) {
    const start = now();
    await typeKey(n);
    record("keystroke edit only", now() - start);
  }

  // What the editor asks once the text is as typed: signature help, member completion, hover.
  const settled = async <T>(ask: () => Thenable<T>, nonEmpty: (value: T) => boolean, action: string) => {
    for (let n = 0; n < rounds; n++) {
      const start = now();
      const value = await ask();
      const ms = now() - start;
      if (!nonEmpty(value)) throw new Error(`${action}: no answer`);
      record(action, ms);
    }
  };
  await settled(() => vscode.commands.executeCommand<vscode.Hover[]>("vscode.executeHoverProvider", uri, hover), (v) => (v?.length ?? 0) > 0, "hover");
  if (layout.picks.call) {
    const call = at(layout.picks.call);
    await settled(
      () => vscode.commands.executeCommand<vscode.SignatureHelp>("vscode.executeSignatureHelpProvider", uri, call, "("),
      (v) => (v?.signatures.length ?? 0) > 0,
      "signature help",
    );
  }
  if (layout.picks.member) {
    const member = at(layout.picks.member);
    await settled(
      () => vscode.commands.executeCommand<vscode.CompletionList>("vscode.executeCompletionItemProvider", uri, member, "."),
      (v) => (v?.items.length ?? 0) > 0,
      "completion member",
    );
  }
  await settled(() => vscode.commands.executeCommand("vscode.provideDocumentSemanticTokens", uri), (v) => v !== undefined, "semantic tokens (whole file)");

  // Until the editor shows the result of an edit that changes the program's meaning.
  const local = "editor_local := ";
  const valueAt = document.lineAt(layout.localLine).text.indexOf(local) + local.length;
  const localRange = (width: number) => new vscode.Range(layout.localLine, valueAt, layout.localLine, valueAt + width);
  const missing = "editor_missing";
  for (let r = 0; r < rounds; r++) {
    const toFloat = r % 2 === 0;
    const start = now();
    await replace(document, localRange(toFloat ? 1 : 3), toFloat ? "1.5" : "1");
    record("body edit hint", await untilHint(layout.localLine, toFloat ? "float" : "s64", start));
  }
  // The hints alternate; an odd count leaves `1.5`, and the edits below expect `1`.
  const written = document.lineAt(layout.localLine).text.slice(valueAt).match(/^[\d.]+/)![0];
  if (written !== "1") await replace(document, localRange(written.length), "1");
  const diagnostics = (predicate: (d: vscode.Diagnostic[]) => boolean, start: number, timeout = 60_000) =>
    new Promise<number>((resolve, reject) => {
      const check = () => {
        if (!predicate(vscode.languages.getDiagnostics(uri))) return;
        listener.dispose();
        clearTimeout(timer);
        resolve(now() - start);
      };
      const listener = vscode.languages.onDidChangeDiagnostics(check);
      const timer = setTimeout(() => {
        listener.dispose();
        reject(new Error("diagnostics did not change"));
      }, timeout);
      check();
    });
  const names = (d: vscode.Diagnostic[]) => d.some((x) => x.message.includes(missing));
  for (let r = 0; r < rounds; r++) {
    let start = now();
    await replace(document, localRange(1), missing);
    record("body edit errors", await diagnostics(names, start));
    start = now();
    await replace(document, localRange(missing.length), "1");
    record("body edit errors cleared", await diagnostics((d) => !names(d), start));
  }
  fs.writeFileSync(process.env.JACKET_LATENCY_OUT!, JSON.stringify(Object.fromEntries(times)));
}
