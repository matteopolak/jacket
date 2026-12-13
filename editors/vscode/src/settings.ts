// The extension's settings live under `jacket.*`. The `jai.*` names they replaced are deprecated but
// still read: a value set only under the old name keeps working until the user moves it.
import * as vscode from "vscode";
import { sectionFor, type Inspected } from "./settingSection";

/** The value of `jacket.<key>`, or of the deprecated `jai.<key>` when only that one is set. */
export function setting<T>(key: string, fallback: T, scope?: vscode.ConfigurationScope | null): T;
export function setting<T>(key: string, fallback?: undefined, scope?: vscode.ConfigurationScope | null): T | undefined;
export function setting<T>(key: string, fallback?: T, scope?: vscode.ConfigurationScope | null): T | undefined {
  const current = vscode.workspace.getConfiguration("jacket", scope);
  const old = vscode.workspace.getConfiguration("jai", scope);
  const source = sectionFor(current.inspect(key), old.inspect(key)) === "jai" ? old : current;
  return fallback === undefined ? source.get<T>(key) : source.get<T>(key, fallback);
}

/** Whether a configuration change touched `jacket.<key>` or its deprecated `jai.<key>` (the whole section without a key). */
export function affects(event: vscode.ConfigurationChangeEvent, key?: string): boolean {
  const suffix = key === undefined ? "" : `.${key}`;
  return event.affectsConfiguration(`jacket${suffix}`) || event.affectsConfiguration(`jai${suffix}`);
}

/** Writes `jacket.<key>`. */
export async function updateSetting(key: string, value: unknown, target: vscode.ConfigurationTarget): Promise<void> {
  await vscode.workspace.getConfiguration("jacket").update(key, value, target);
}

/** Every setting that has a deprecated `jai.*` name. */
const MOVED = [
  "server.path",
  "compiler.path",
  "formatter.path",
  "jacket.path",
  "stdlib.path",
  "stdlib.prelude",
  "toolchain.autoDownload",
  "toolchain.preferDownloaded",
  "completion.autoImport",
  "completion.callSnippets",
  "diagnostics.underlineRelated",
  "inlayHints.closingBraceMinLines",
  "compileTime.evaluationBudget",
  "compileTime.checkTimeLimit",
  "compileTime.costLensSteps",
  "run.arguments",
  "indexing",
  "tests.codeLens",
  "tests.arguments",
  "trace.server",
];

/**
 * "Jacket: Move Settings to jacket.*": copies each `jai.*` value the user set (user, workspace and
 * workspace folder) to its `jacket.*` name, unless that is set there already, and removes the old one.
 * Returns how many values moved.
 */
export async function moveSettings(): Promise<number> {
  let moved = 0;
  for (const key of MOVED) {
    moved += await move(key, "globalValue", vscode.ConfigurationTarget.Global, undefined);
    moved += await move(key, "workspaceValue", vscode.ConfigurationTarget.Workspace, undefined);
    for (const folder of vscode.workspace.workspaceFolders ?? []) {
      moved += await move(key, "workspaceFolderValue", vscode.ConfigurationTarget.WorkspaceFolder, folder.uri);
    }
  }
  return moved;
}

async function move(
  key: string,
  field: "globalValue" | "workspaceValue" | "workspaceFolderValue",
  target: vscode.ConfigurationTarget,
  scope: vscode.Uri | undefined,
): Promise<number> {
  const old = vscode.workspace.getConfiguration("jai", scope);
  const value = (old.inspect(key) as Inspected | undefined)?.[field];
  if (value === undefined) return 0;
  const current = vscode.workspace.getConfiguration("jacket", scope);
  if ((current.inspect(key) as Inspected | undefined)?.[field] === undefined) await current.update(key, value, target);
  await old.update(key, undefined, target);
  return 1;
}
