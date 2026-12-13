// "Jacket: Run File" (`jacket run <file>`), "Build File" and "Check File" (`jaic <file> [-check]`) as a
// task, so the output shows in a terminal and the task can be rerun.
import * as path from "node:path";
import * as vscode from "vscode";
import { type JaicCommand, jaicArguments } from "./jaicArguments";
import { type Invocation, type ProgramArgument, runInvocation } from "./programLens";
import { setting } from "./settings";

export type { JaicCommand };

/** The tools the commands start, each found when asked for; undefined (after telling the user) when there is none. */
export interface Tools {
  compiler(): { path: string; env: Record<string, string> } | undefined;
  jacket(): { path: string; env: Record<string, string> } | undefined;
}

/** Asks to trust the workspace: compiling and running execute its compile-time code and its program. */
export function requireTrust(what: string): boolean {
  if (vscode.workspace.isTrusted) return true;
  void vscode.window
    .showWarningMessage(`Jacket: trust this workspace to ${what}: they execute its compile-time code.`, "Manage Workspace Trust")
    .then((choice) => {
      if (choice) void vscode.commands.executeCommand("workbench.trust.manage");
    });
  return false;
}

/** Tells the user that `jaic` was not found, and where to set it. */
export function compilerMissing(): void {
  void vscode.window
    .showErrorMessage("Jacket: jaic was not found. Set jacket.compiler.path, put jaic on PATH, or run \"Jacket: Download Toolchain\".", "Open Settings")
    .then((choice) => {
      if (choice) void vscode.commands.executeCommand("workbench.action.openSettings", "jacket.compiler.path");
    });
}

/** "Run" over a program's `main`: the task of `runInvocation`. */
export async function runProgram(program: ProgramArgument, tools: Tools): Promise<void> {
  if (!requireTrust("run programs")) return;
  const uri = vscode.Uri.file(program.file);
  const extra = setting<string[]>("run.arguments", [], uri);
  const invocation = runInvocation(program, extra);
  const tool = invocation.tool === "jaic" ? tools.compiler() : tools.jacket();
  if (!tool) return;
  // The build may read other files than the lens's: save what is open.
  await vscode.workspace.saveAll(false);
  await startTask(invocation, tool, uri, "run", true);
}

async function startTask(invocation: Invocation, tool: { path: string; env: Record<string, string> }, uri: vscode.Uri, command: string, focus: boolean): Promise<void> {
  const label = `${command} ${path.basename(uri.fsPath)}`;
  const definition: vscode.TaskDefinition = { type: "jai", command, file: uri.fsPath };
  const task = new vscode.Task(
    definition,
    vscode.workspace.getWorkspaceFolder(uri) ?? vscode.TaskScope.Workspace,
    label,
    "jai",
    new vscode.ProcessExecution(tool.path, invocation.args, { cwd: invocation.cwd, env: tool.env }),
  );
  task.presentationOptions = { reveal: vscode.TaskRevealKind.Always, panel: vscode.TaskPanelKind.Dedicated, clear: true, focus };
  await vscode.tasks.executeTask(task);
}

/** The saved `.jai` file of the active editor, after telling the user why there is none. */
async function activeJaiFile(): Promise<vscode.TextDocument | undefined> {
  const document = vscode.window.activeTextEditor?.document;
  if (!document || document.languageId !== "jai") {
    void vscode.window.showWarningMessage("Jacket: open a .jai file first.");
    return undefined;
  }
  if (!requireTrust("run, build or check files")) return undefined;
  if (document.isUntitled) {
    void vscode.window.showWarningMessage("Jacket: save the file first; the tools work on files on disk.");
    return undefined;
  }
  return document;
}

/** "Run File": builds the active file natively and runs it, as the Run lens does for a file nothing else builds. */
export async function runFile(tools: Tools): Promise<void> {
  const document = await activeJaiFile();
  if (!document) return;
  const file = document.uri.fsPath;
  await runProgram({ uri: document.uri.toString(), file, via: "file", target: file, projectRoot: path.dirname(file) }, tools);
}

export async function runJaic(
  command: JaicCommand,
  compiler: string | undefined,
  env: Record<string, string>,
): Promise<void> {
  const document = await activeJaiFile();
  if (!document) return;
  if (!compiler) {
    compilerMissing();
    return;
  }
  if (document.isDirty) await document.save();
  const file = document.uri.fsPath;
  const extra = setting<string[]>("run.arguments", [], document.uri);
  const invocation: Invocation = { tool: "jaic", args: jaicArguments(command, file, extra), cwd: path.dirname(file) };
  await startTask(invocation, { path: compiler, env }, document.uri, command, false);
}
