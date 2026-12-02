// The VS Code side of `relatedNotes.ts`: a wavy underline, in the `jai.relatedDiagnostic` colour,
// under each place a diagnostic's note points to. `jai.diagnostics.underlineRelated` turns it off.
import * as vscode from "vscode";
import { relatedNoteRanges } from "./relatedNotes";

const SETTING = "diagnostics.underlineRelated";

function enabled(): boolean {
  return vscode.workspace.getConfiguration("jai").get<boolean>(SETTING, true);
}

/**
 * Keeps the underlines of every visible editor up to date with its diagnostics. Returns what
 * removes them.
 *
 * @example
 * context.subscriptions.push(underlineRelatedNotes());
 */
export function underlineRelatedNotes(): vscode.Disposable {
  // Theme colours are CSS variables in the workbench: the underline follows the theme.
  const decoration = vscode.window.createTextEditorDecorationType({
    textDecoration: "underline wavy var(--vscode-jai-relatedDiagnostic)",
  });
  const draw = (editor: vscode.TextEditor): void => {
    const ranges = enabled() ? relatedNoteRanges(vscode.languages.getDiagnostics(editor.document.uri), vscode.DiagnosticSeverity.Hint) : [];
    editor.setDecorations(decoration, ranges);
  };
  const drawAll = (): void => vscode.window.visibleTextEditors.forEach(draw);
  drawAll();
  return vscode.Disposable.from(
    decoration,
    vscode.languages.onDidChangeDiagnostics((event) => {
      const changed = new Set(event.uris.map((uri) => uri.toString()));
      for (const editor of vscode.window.visibleTextEditors) {
        if (changed.has(editor.document.uri.toString())) draw(editor);
      }
    }),
    vscode.window.onDidChangeVisibleTextEditors((editors) => editors.forEach(draw)),
    vscode.workspace.onDidChangeConfiguration((event) => {
      if (event.affectsConfiguration(`jai.${SETTING}`)) drawAll();
    }),
  );
}
