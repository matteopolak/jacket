// "Jai" debug configurations. On Linux and macOS a program is debugged by `jacket debug`, which
// builds it and speaks the Debug Adapter Protocol (see `nativeDebug.ts`). On Windows, and for a
// configuration naming `program`, the file is built with `jaic -O0` (debug information is on by
// default) and the executable handed to CodeLLDB (`vadimcn.vscode-lldb`).
import { runBuild } from "./buildRun";
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import * as vscode from "vscode";
import { setting } from "./settings";
import { buildArguments, jacketBuildArguments, programPath, reportedProgram, splitArguments } from "./debugBuild";
import { adapterCommand, completeConfiguration, followOn, type CompileTimeConfiguration } from "./compileTimeDebug";
import { jacketDebug, jacketDebugArguments, optimizedWarning, projectConfiguration, type NativeConfiguration } from "./nativeDebug";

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

/** Resolves `{ "type": "jai", "request": "launch" }`: for `jacket debug` as it is, else to a CodeLLDB configuration. */
export class JaiDebugProvider implements vscode.DebugConfigurationProvider, vscode.DebugAdapterDescriptorFactory {
  constructor(private readonly host: DebugHost) {}

  /** Completes the empty configuration VS Code passes when there is no launch.json. */
  resolveDebugConfiguration(folder: vscode.WorkspaceFolder | undefined, config: vscode.DebugConfiguration): vscode.DebugConfiguration {
    const document = vscode.window.activeTextEditor?.document;
    const open = document?.fileName;
    if (config.type === undefined) {
      const project = projectConfiguration(open, folder?.uri.fsPath, process.platform, fs.existsSync, document?.getText());
      if (project) return { ...config, ...project };
    }
    // A test's configuration is complete: it debugs no file.
    if ((config as NativeConfiguration).testSelection !== undefined) return config;
    return completeConfiguration(config, "jai", open, fs.existsSync);
  }

  createDebugAdapterDescriptor(session: vscode.DebugSession): vscode.DebugAdapterDescriptor {
    const debug = jacketDebug(session.configuration as NativeConfiguration, process.platform, fs.existsSync);
    const jacket = debug && this.host.jacket();
    // The host has already told the user that jacket is missing and which setting names it.
    if (!debug || !jacket) throw new Error("the jacket tool was not found: set jacket.jacket.path, or put it on PATH");
    const settingName = debug.testSelection === undefined ? "run.arguments" : "tests.arguments";
    const extra = setting<string[]>(settingName, [], session.workspaceFolder?.uri);
    const warning = optimizedWarning(extra, settingName);
    if (warning) void vscode.window.showWarningMessage(warning);
    return new vscode.DebugAdapterExecutable(jacket.path, jacketDebugArguments(debug, extra), { cwd: debug.projectRoot, env: { ...process.env, ...jacket.env } as Record<string, string> });
  }

  /** Builds the program for CodeLLDB, once `${file}` and the other variables are substituted. */
  async resolveDebugConfigurationWithSubstitutedVariables(folder: vscode.WorkspaceFolder | undefined, config: vscode.DebugConfiguration): Promise<vscode.DebugConfiguration | undefined> {
    if (!vscode.workspace.isTrusted) {
      void vscode.window.showWarningMessage("Jacket: trust this workspace to debug: building runs its compile-time code.");
      return undefined;
    }
    // `jacket debug` builds the project itself when the session starts.
    if (jacketDebug(config as NativeConfiguration, process.platform, fs.existsSync)) return config;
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
    const extra = splitArguments(setting<string[]>("run.arguments", [], folder?.uri));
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
      const built = await buildReporting(jacket.path, jacketBuildArguments(target, extra.build), jacket.env, buildCwd, config.bin);
      failure = built.failure;
      program = program ?? built.program;
    } else {
      const compiler = this.host.compiler();
      if (!compiler) return undefined;
      program = program ?? programPath(file, process.platform);
      failure = await runBuild(compiler.path, buildArguments(file, program, extra.build), compiler.env, buildCwd);
    }
    if (failure || !program) {
      void vscode.window.showErrorMessage(`Jacket: the build failed.\n${failure ?? "it wrote no executable"}`, { modal: true });
      return undefined;
    }
    return lldbConfiguration(config.name ?? `Debug ${path.basename(file)}`, program, config.args ?? extra.program, cwd);
  }
}

/** Runs a build that reports its executable through `JAIC_REPORT_EXE`: the executable, or the output of the failed build. */
async function buildReporting(tool: string, args: string[], env: Record<string, string>, cwd: string, bin?: string): Promise<{ program?: string; failure?: string }> {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "jacket-debug-"));
  const report = path.join(folder, "executable");
  try {
    const failure = await runBuild(tool, args, { ...env, JAIC_REPORT_EXE: report }, cwd);
    if (failure) return { failure };
    const program = reportedProgram(fs.existsSync(report) ? fs.readFileSync(report, "utf8") : "", bin);
    if (program) return { program };
    return { failure: bin === undefined ? "the build reported no executable; a build script may have turned the output off" : `the build wrote no program named ${bin}` };
  } finally {
    fs.rmSync(folder, { recursive: true, force: true });
  }
}

/** The debugger for compile-time code: starts `jaic` or `jacket build` as the debug adapter (see `compileTimeDebug.ts`). */
export class CompileTimeDebugProvider implements vscode.DebugConfigurationProvider, vscode.DebugAdapterDescriptorFactory {
  constructor(private readonly host: DebugHost) {}

  /** Completes the empty configuration VS Code passes when there is no launch.json. */
  resolveDebugConfiguration(_folder: vscode.WorkspaceFolder | undefined, config: vscode.DebugConfiguration): vscode.DebugConfiguration {
    if (config.request === "attach") return config;
    return completeConfiguration(config, "jai-compile-time", vscode.window.activeTextEditor?.document.fileName, fs.existsSync);
  }

  /** Checks the configuration once `${file}` and the other variables are substituted. */
  resolveDebugConfigurationWithSubstitutedVariables(_folder: vscode.WorkspaceFolder | undefined, config: vscode.DebugConfiguration): vscode.DebugConfiguration | undefined {
    if (!vscode.workspace.isTrusted) {
      void vscode.window.showWarningMessage("Jacket: trust this workspace to debug: the compiler runs its compile-time code.");
      return undefined;
    }
    if (config.request === "attach") {
      if (typeof config.port !== "number" || typeof config.token !== "string") {
        void vscode.window.showWarningMessage('Jacket: attaching needs the "port" and "token" the compiler printed ("jaic: debugger listening on 127.0.0.1:PORT token=TOKEN").');
        return undefined;
      }
      return config;
    }
    const file: string | undefined = config.file ?? vscode.window.activeTextEditor?.document.fileName;
    if (!file || !file.endsWith(".jai")) {
      void vscode.window.showWarningMessage('Jacket: name the file to debug: set "file" in the launch configuration, or open a .jai file.');
      return undefined;
    }
    return { ...config, file };
  }

  createDebugAdapterDescriptor(session: vscode.DebugSession): vscode.DebugAdapterDescriptor {
    const config = session.configuration as CompileTimeConfiguration;
    if (session.configuration.request === "attach") {
      return new vscode.DebugAdapterServer(session.configuration.port, session.configuration.host ?? "127.0.0.1");
    }
    const viaJacket = config.via === "project" || config.via === "script";
    const tool = viaJacket ? this.host.jacket() : this.host.compiler();
    // The host has already told the user which tool is missing and which setting names it.
    if (!tool) throw new Error(`the ${viaJacket ? "jacket" : "jaic"} tool was not found: set ${viaJacket ? "jacket.jacket.path" : "jacket.compiler.path"}, or put it on PATH`);
    const extra = setting<string[]>("run.arguments", [], session.workspaceFolder?.uri);
    const command = adapterCommand(config, config.file ?? "", extra);
    return new vscode.DebugAdapterExecutable(tool.path, command.args, { cwd: command.cwd, env: { ...process.env, ...tool.env } as Record<string, string> });
  }
}

/** Starts the configuration a finished compile-time session names (`followWith`), for example CodeLLDB on the program just built. */
export function followCompileTimeSessions(): vscode.Disposable {
  const exits = new Map<string, number>();
  const tracker = vscode.debug.registerDebugAdapterTrackerFactory("jai-compile-time", {
    createDebugAdapterTracker(session) {
      return {
        onDidSendMessage(message: { type?: string; event?: string; body?: { exitCode?: number } }) {
          if (message.type === "event" && message.event === "exited" && typeof message.body?.exitCode === "number") exits.set(session.id, message.body.exitCode);
        },
      };
    },
  });
  const ended = vscode.debug.onDidTerminateDebugSession((session) => {
    if (session.type !== "jai-compile-time") return;
    const next = followOn(session.configuration as CompileTimeConfiguration, exits.get(session.id));
    exits.delete(session.id);
    if (next) void vscode.debug.startDebugging(session.workspaceFolder, next);
  });
  return vscode.Disposable.from(tracker, ended);
}
