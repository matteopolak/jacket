// "Jai" debug configurations: build the file with `jaic -O0` (DWARF is on by default) and hand the
// executable to CodeLLDB (`vadimcn.vscode-lldb`), which reads jaic's debug info.
import { execFile } from "node:child_process";
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import * as vscode from "vscode";
import { setting } from "./settings";
import { buildArguments, jacketBuildArguments, programPath, reportedProgram } from "./debugBuild";

export const LLDB_EXTENSION = "vadimcn.vscode-lldb";

/** The CodeLLDB launch configuration for a built Jai program. */
export function lldbConfiguration(name: string, program: string, args: readonly string[], cwd: string): vscode.DebugConfiguration {
  return { type: "lldb", request: "launch", name, program, args: [...args], cwd };
}

export interface DebugHost {
  /** The `jaic` to build with and its environment; undefined (after telling the user) when there is none. */
  compiler(): { path: string; env: Record<string, string> } | undefined;
  /** The `jacket` that builds a project entry or a build script; undefined (after telling the user) when there is none. */
  jacket(): { path: string; env: Record<string, string> } | undefined;
}

/** Resolves `{ "type": "jai", "request": "launch", "file": "${file}" }` to a CodeLLDB configuration. */
export class JaiDebugProvider implements vscode.DebugConfigurationProvider {
  constructor(private readonly host: DebugHost) {}

  async resolveDebugConfiguration(folder: vscode.WorkspaceFolder | undefined, config: vscode.DebugConfiguration): Promise<vscode.DebugConfiguration | undefined> {
    if (!vscode.workspace.isTrusted) {
      void vscode.window.showWarningMessage("Jacket: trust this workspace to debug: building runs its compile-time code.");
      return undefined;
    }
    if (!vscode.extensions.getExtension(LLDB_EXTENSION)) {
      void vscode.window
        .showErrorMessage(`Jacket: debugging needs the CodeLLDB extension (${LLDB_EXTENSION}). Install it, then start again.`, "Install CodeLLDB")
        .then((choice) => {
          if (choice) void vscode.commands.executeCommand("workbench.extensions.installExtension", LLDB_EXTENSION);
        });
      return undefined;
    }
    const file: string | undefined = config.file ?? vscode.window.activeTextEditor?.document.fileName;
    if (!file || !file.endsWith(".jai")) {
      void vscode.window.showWarningMessage('Jacket: name the file to debug: set "file" in the launch configuration, or open a .jai file.');
      return undefined;
    }
    const extra = setting<string[]>("run.arguments", [], folder?.uri);
    // A project entry or a build script is built by `jacket`, which reports the executable it wrote:
    // a build script may name it anything.
    const viaJacket = config.via === "project" || config.via === "script";
    const target: string = viaJacket ? (config.target ?? file) : file;
    const buildCwd: string = viaJacket ? (config.projectRoot ?? path.dirname(file)) : path.dirname(file);
    const cwd: string = config.cwd ?? buildCwd;
    let program: string | undefined = config.program;
    let failure: string | undefined;
    if (viaJacket) {
      const jacket = this.host.jacket();
      if (!jacket) return undefined;
      const built = await buildReporting(jacket.path, jacketBuildArguments(target, extra), jacket.env, buildCwd);
      failure = built.failure;
      program = program ?? built.program;
    } else {
      const compiler = this.host.compiler();
      if (!compiler) return undefined;
      program = program ?? programPath(file, process.platform);
      failure = await build(compiler.path, buildArguments(file, program, extra), compiler.env, buildCwd);
    }
    if (failure || !program) {
      void vscode.window.showErrorMessage(`Jacket: the build failed.\n${failure ?? "it wrote no executable"}`, { modal: true });
      return undefined;
    }
    return lldbConfiguration(config.name ?? `Debug ${path.basename(file)}`, program, config.args ?? [], cwd);
  }
}

/** Runs the build; the compiler's output when it fails, otherwise undefined. */
function build(compiler: string, args: string[], env: Record<string, string>, cwd: string): Promise<string | undefined> {
  return new Promise((resolve) => {
    execFile(compiler, args, { cwd, env: { ...process.env, ...env } }, (error, stdout, stderr) => {
      resolve(error ? `${stdout}${stderr}`.trim() || error.message : undefined);
    });
  });
}

/** Runs a build that reports its executable through `JAIC_REPORT_EXE`: the executable, or the output of the failed build. */
async function buildReporting(tool: string, args: string[], env: Record<string, string>, cwd: string): Promise<{ program?: string; failure?: string }> {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "jacket-debug-"));
  const report = path.join(folder, "executable");
  try {
    const failure = await build(tool, args, { ...env, JAIC_REPORT_EXE: report }, cwd);
    if (failure) return { failure };
    const program = reportedProgram(fs.existsSync(report) ? fs.readFileSync(report, "utf8") : "");
    return program ? { program } : { failure: "the build reported no executable; a build script may have turned the output off" };
  } finally {
    fs.rmSync(folder, { recursive: true, force: true });
  }
}
