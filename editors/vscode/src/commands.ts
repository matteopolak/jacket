// "Jacket: Run File", "Build File" and "Check File": `jaic <file> [-interp|-check]` as a task, so the
// output shows in a terminal and the task can be rerun.
import * as path from "node:path";
import * as vscode from "vscode";
import { setting } from "./settings";

export type JaicCommand = "run" | "build" | "check";

/** The mode option each command passes to `jaic`: running interprets, building is the default. */
const modeOption: Record<JaicCommand, string[]> = { run: ["-interp"], build: [], check: ["-check"] };

/** The `jaic` arguments for a command on `file`. */
export function jaicArguments(command: JaicCommand, file: string, extra: readonly string[]): string[] {
  return [file, ...modeOption[command], ...extra];
}

export async function runJaic(
  command: JaicCommand,
  compiler: string | undefined,
  env: Record<string, string>,
): Promise<void> {
  const editor = vscode.window.activeTextEditor;
  const document = editor?.document;
  if (!document || document.languageId !== "jai") {
    void vscode.window.showWarningMessage("Jacket: open a .jai file first.");
    return;
  }
  if (!vscode.workspace.isTrusted) {
    // Compiling and running execute the workspace's compile-time code and program.
    void vscode.window
      .showWarningMessage("Jacket: trust this workspace to run, build or check files: they execute its compile-time code.", "Manage Workspace Trust")
      .then((choice) => {
        if (choice) void vscode.commands.executeCommand("workbench.trust.manage");
      });
    return;
  }
  if (document.isUntitled) {
    void vscode.window.showWarningMessage("Jacket: save the file first; jaic works on files on disk.");
    return;
  }
  if (!compiler) {
    void vscode.window
      .showErrorMessage("Jacket: jaic was not found. Set jacket.compiler.path, put jaic on PATH, or run \"Jacket: Download Toolchain\".", "Open Settings")
      .then((choice) => {
        if (choice) void vscode.commands.executeCommand("workbench.action.openSettings", "jacket.compiler.path");
      });
    return;
  }
  if (document.isDirty) await document.save();
  const file = document.uri.fsPath;
  const extra = setting<string[]>("run.arguments", [], document.uri);
  const folder = vscode.workspace.getWorkspaceFolder(document.uri);
  const definition: vscode.TaskDefinition = { type: "jai", command, file };
  const task = new vscode.Task(
    definition,
    folder ?? vscode.TaskScope.Workspace,
    `${command} ${path.basename(file)}`,
    "jai",
    new vscode.ProcessExecution(compiler, jaicArguments(command, file, extra), {
      cwd: path.dirname(file),
      env,
    }),
  );
  task.presentationOptions = {
    reveal: vscode.TaskRevealKind.Always,
    panel: vscode.TaskPanelKind.Dedicated,
    clear: true,
    focus: command === "run",
  };
  await vscode.tasks.executeTask(task);
}
