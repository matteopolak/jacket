// The VS Code side of `docCode.ts`: dims the Jai code blocks in comments, whatever colours the
// theme gives their tokens. `jacket.comments.dimCode` turns it off.
import * as vscode from "vscode";
import { docCodeSpans } from "./docCode";
import { affects, setting } from "./settings";

const SETTING = "comments.dimCode";
const DELAY_MS = 150;

/**
 * Dims the code blocks of every visible Jai editor and keeps them current as the text changes.
 * Returns what removes the dimming.
 *
 * @example
 * context.subscriptions.push(dimDocumentationCode());
 */
export function dimDocumentationCode(): vscode.Disposable {
  const decoration = vscode.window.createTextEditorDecorationType({ opacity: "0.55" });
  const draw = (editor: vscode.TextEditor): void => {
    if (editor.document.languageId !== "jai") return;
    const lines = Array.from({ length: editor.document.lineCount }, (_, i) => editor.document.lineAt(i).text);
    const ranges = setting<boolean>(SETTING, true) ? docCodeSpans(lines).map((s) => new vscode.Range(s.line, s.start, s.line, s.end)) : [];
    editor.setDecorations(decoration, ranges);
  };
  const drawAll = (): void => vscode.window.visibleTextEditors.forEach(draw);
  let timer: NodeJS.Timeout | undefined;
  const later = (): void => {
    clearTimeout(timer);
    timer = setTimeout(drawAll, DELAY_MS);
  };
  drawAll();
  return vscode.Disposable.from(
    decoration,
    { dispose: () => clearTimeout(timer) },
    vscode.workspace.onDidChangeTextDocument((event) => {
      if (event.contentChanges.length > 0 && event.document.languageId === "jai") later();
    }),
    vscode.window.onDidChangeVisibleTextEditors(later),
    vscode.workspace.onDidChangeConfiguration((event) => {
      if (affects(event, SETTING)) drawAll();
    }),
  );
}
