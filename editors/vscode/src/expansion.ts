// jailsp's own commands: `jai.showExpansion` (a code action for `#insert`, `#run` and macro calls)
// returns the generated code, which opens as a read-only `jai-expansion:` document, and
// `jai.showPolymorphs` (a code lens) returns the instances of a polymorphic procedure, and
// `jai.showCompileTimeCosts` (a code lens over costly `#run`s) returns every compile-time
// evaluation of the program, costliest first.
import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";
import { generatedStop } from "./generatedCode";

export const EXPANSION_SCHEME = "jai-expansion";

interface Expansion {
  uri: string;
  kind: string;
  text: string;
  /** The `#insert`, macro call or `#run` the text is of. */
  source?: { uri: string; range: { start: { line: number; character: number } } };
}

/** One row of the `jai.showCompileTimeCosts` answer. */
interface CompileTimeCost {
  uri: string;
  range: { start: { line: number; character: number }; end: { line: number; character: number } };
  title: string;
  steps: number;
}

export class ExpansionDocuments implements vscode.TextDocumentContentProvider {
  /** Texts from `jai.showExpansion` results, by `Uri.toString()`. */
  private readonly texts = new Map<string, { original: string; text: string }>();
  private readonly changed = new vscode.EventEmitter<vscode.Uri>();
  readonly onDidChange = this.changed.event;

  constructor(private readonly client: () => LanguageClient | undefined) {}

  async provideTextDocumentContent(uri: vscode.Uri): Promise<string> {
    // A compile-time debug session knows the text it is stopped in, which is the one that runs.
    const session = vscode.debug.activeDebugSession;
    if (session?.type === "jai-compile-time") {
      const answer = await Promise.resolve(session.customRequest("source", { source: { path: uri.toString(true) } })).catch(() => undefined);
      if (typeof answer?.content === "string") return answer.content;
    }
    const known = this.texts.get(uri.toString());
    const client = this.client();
    if (client?.isRunning()) {
      // Recompute: the source may have changed since the command ran.
      const original = known?.original ?? `${EXPANSION_SCHEME}://${uri.path}?${uri.query}`;
      const text = await client.sendRequest<string | null>("jai/source", { uri: original }).catch(() => null);
      if (typeof text === "string") return text;
    }
    return known?.text ?? "// The expansion is no longer available: the language server is not running.\n";
  }

  /** Middleware for `workspace/executeCommand` results. */
  async handle(command: string, result: unknown): Promise<unknown> {
    if ((command === "jai.showExpansion" || command === "jai.showExpansionBeside") && result && typeof result === "object") {
      const expansion = result as Expansion;
      const uri = vscode.Uri.parse(expansion.uri);
      this.texts.set(uri.toString(), { original: expansion.uri, text: expansion.text });
      this.changed.fire(uri);
      // Generated code opens under its `#insert` unless the beside action asked for a tab of its own.
      if (command === "jai.showExpansion" && expansion.kind === "insert" && expansion.source) {
        await peekGenerated(expansion.source.uri, expansion.source.range.start, uri, 0);
        return result;
      }
      const document = await vscode.workspace.openTextDocument(uri);
      if (document.languageId !== "jai") await vscode.languages.setTextDocumentLanguage(document, "jai");
      await vscode.window.showTextDocument(document, { preview: true, viewColumn: vscode.ViewColumn.Beside });
    } else if (command === "jai.showExpansion" || command === "jai.showExpansionBeside") {
      void vscode.window.showInformationMessage("Jacket: the compile has not produced code here yet.");
    } else if (command === "jai.showPolymorphs" && Array.isArray(result)) {
      const instances = result.map(String);
      if (instances.length === 0) {
        void vscode.window.showInformationMessage("Jacket: nothing has instantiated this procedure yet.");
      } else {
        await vscode.window.showQuickPick(instances, {
          title: `${instances.length} polymorph instance${instances.length === 1 ? "" : "s"}`,
          canPickMany: false,
        });
      }
    } else if (command === "jai.showCompileTimeCosts" && Array.isArray(result)) {
      await showCompileTimeCosts(result as CompileTimeCost[]);
    }
    return result;
  }
}

/** Pick one of the program's compile-time evaluations, costliest first, to go to it. */
async function showCompileTimeCosts(costs: CompileTimeCost[]): Promise<void> {
  if (costs.length === 0) {
    void vscode.window.showInformationMessage("Jacket: no compile-time code has run in this program.");
    return;
  }
  const items = costs.map((cost) => {
    const uri = vscode.Uri.parse(cost.uri);
    return {
      label: cost.title,
      description: `${vscode.workspace.asRelativePath(uri)}:${cost.range.start.line + 1}`,
      cost,
      uri,
    };
  });
  const picked = await vscode.window.showQuickPick(items, {
    title: `${items.length} compile-time evaluation${items.length === 1 ? "" : "s"}, costliest first`,
    matchOnDescription: true,
  });
  if (!picked) return;
  const { start, end } = picked.cost.range;
  const range = new vscode.Range(start.line, start.character, end.line, end.character);
  await vscode.window.showTextDocument(picked.uri, { selection: range });
}

/**
 * Shows `document` (the text an `#insert` generated) as a peek under the `#insert` at `at` of
 * `source`, at line `line`. The peek is a read-only editor of the same `jai-expansion:` document the
 * debugger stops in.
 */
async function peekGenerated(source: string, at: { line: number; character: number }, document: vscode.Uri, line: number): Promise<void> {
  const sourceUri = vscode.Uri.parse(source);
  const position = new vscode.Position(at.line, at.character);
  const target = new vscode.Location(document, new vscode.Range(line, 0, line, 0));
  await vscode.window.showTextDocument(sourceUri, { selection: new vscode.Range(position, position) });
  await vscode.commands.executeCommand("editor.action.peekLocations", sourceUri, position, [target], "peek");
}

/**
 * When a compile-time debug session stops in generated code, shows that code as a peek under the
 * `#insert` that made it, at the line it stopped at; stepping back to a line of a file closes the
 * peek.
 */
export function followGeneratedStops(): vscode.Disposable {
  let peeking = false;
  return vscode.debug.onDidChangeActiveStackItem(async (item) => {
    if (!(item instanceof vscode.DebugStackFrame) || item.session.type !== "jai-compile-time") return;
    const body = await Promise.resolve(item.session.customRequest("stackTrace", { threadId: item.threadId, startFrame: 0, levels: 64 })).catch(() => undefined);
    const frame = (body?.stackFrames as { id: number; line: number; source?: { path?: string } }[] | undefined)?.find((f) => f.id === item.frameId);
    const stop = frame && generatedStop(frame);
    if (stop) {
      peeking = true;
      await peekGenerated(vscode.Uri.file(stop.site.file).toString(), stop.site, vscode.Uri.parse(stop.document), stop.line);
    } else if (peeking) {
      peeking = false;
      await vscode.commands.executeCommand("closeReferenceSearch");
    }
  });
}
