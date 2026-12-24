import { retire } from "./retire";
import * as fs from "node:fs";
import * as os from "node:os";
import * as vscode from "vscode";
import { affects, moveSettings, setting, updateSetting } from "./settings";
import { type ClientCapabilities, DidOpenTextDocumentNotification, type FeatureState, LanguageClient, type LanguageClientOptions, type ServerOptions, State, type StaticFeature, TransportKind } from "vscode-languageclient/node";
import { type JaicCommand, type Tools, compilerMissing, runFile, runJaic, runProgram } from "./commands";
import { CompileTimeDebugProvider, type DebugHost, JaiDebugProvider, followCompileTimeSessions } from "./debug";
import { compileTimeConfiguration, completeConfiguration } from "./compileTimeDebug";
import { debugConfiguration, type ProgramArgument } from "./programLens";
import { hasPendingOpens, orderPendingOpens } from "./openOrder";
import { MissingConfiguredTool, type Settings, findCompiler, findFormatter, findJacket, findServer, nodeEnvironment } from "./discovery";
import { EXPANSION_SCHEME, ExpansionDocuments, followGeneratedStops } from "./expansion";
import { GENERATED_SCHEME, GeneratedDocuments } from "./generated";
import { LimitPopups, type LimitNotice } from "./limitPopups";
import { limitSettings, vscodeLimitUi } from "./limitUi";
import { underlineRelatedNotes } from "./relatedNotesUi";
import { dimDocumentationCode } from "./docCodeUi";
import { toolEnvironment as configuredEnvironment } from "./toolEnvironment";
import type { ProgramStatus } from "./programs";
import { protectsStdlib, type StdlibReadOnly } from "./stdlibReadOnly";
import { ProgramsStatusBar } from "./programsUi";
import { acceptedKey, probeVersion, staleMessage, staleToolchain } from "./pathVersion";
import { withToolFolder } from "./testProcess";
import { OfferedUpdates, type ServerSource, type UpdateAvailable, offerFor } from "./updateNotice";
import { JacketTests, type JacketTool, type LensArgument } from "./testing";
import { ToolchainManager, type Installed } from "./toolchainManager";

/** The editable config buffer; jailsp applies its contents on save. */

let client: LanguageClient | undefined;
let log: vscode.LogOutputChannel;
let serverOutput: vscode.LogOutputChannel;
let toolchain: ToolchainManager;
let installed: Installed | undefined;
let lifecycle: Promise<void> = Promise.resolve();
/**
 * Takes `window.workDoneProgress` out of the client capabilities: jailsp then sends no generic
 * progress, and the indexing progress is only in the status item (`jai/programs`).
 */
class NoWorkDoneProgress implements StaticFeature {
  fillClientCapabilities(capabilities: ClientCapabilities): void {
    if (capabilities.window) capabilities.window.workDoneProgress = false;
  }

  initialize(): void {}

  getState(): FeatureState {
    return { kind: "static" };
  }

  clear(): void {}
}

/** The status bar item: whether jailsp is checking, and the menu of its programs. */
let programs: ProgramsStatusBar;

/** Tells the user when a compile-time limit stopped code, once for each evaluation until they edit. */
const limitPopups = new LimitPopups(vscodeLimitUi);
const ACCEPTED_KEY = "jai.toolchain.acceptedStale";
/** The releases the user has been told are available, so a restarted server does not repeat them. */
const offeredUpdates = new OfferedUpdates();
let extensionContext: vscode.ExtensionContext;
/** Per client: resolves once the didOpens it is sending are out (see `orderPendingOpens`). */
const openings = new WeakMap<LanguageClient, () => Promise<void>>();

function settings(): Settings {
  return {
    serverPath: setting<string>("server.path"),
    compilerPath: setting<string>("compiler.path"),
    formatterPath: setting<string>("formatter.path"),
    jacketPath: setting<string>("jacket.path"),
    preferToolchain: setting<boolean>("toolchain.preferDownloaded", false),
  };
}

/** Environment shared by the language server and compiler commands. */
function toolEnvironment(): Record<string, string> {
  return configuredEnvironment((name) => setting<string>(name), process.env, os.homedir());
}

/** `jacket` and the environment to run it in: the compiler the editor is set to use comes first on its PATH. */
function findJacketTool(): JacketTool | undefined {
  const jacket = locate(() => findJacket(settings(), nodeEnvironment(), installed?.dir));
  if (!jacket) {
    void vscode.window
      .showErrorMessage("Jacket: jacket was not found. Set jacket.jacket.path, put jacket on PATH, or run \"Jacket: Download Toolchain\".", "Open Settings")
      .then((choice) => {
        if (choice) void vscode.commands.executeCommand("workbench.action.openSettings", "jacket.jacket.path");
      });
    return undefined;
  }
  const compiler = locate(() => findCompiler(settings(), nodeEnvironment(), installed?.dir));
  return { path: jacket.path, env: withToolFolder(toolEnvironment(), compiler?.path, process.platform) };
}

function locate<T>(find: () => T): T | undefined {
  try {
    return find();
  } catch (error) {
    if (error instanceof MissingConfiguredTool) {
      log.error(error.message);
      void vscode.window.showErrorMessage(`Jacket: ${error.message}.`, "Open Settings").then((choice) => {
        if (choice) void vscode.commands.executeCommand("workbench.action.openSettings", error.setting);
      });
      return undefined;
    }
    throw error;
  }
}

/** The stdlib folder jailsp reads, from `jai/programs`. */
let stdlibUri: string | undefined;
/** Stdlib files already made read-only, so a later "Toggle Active Editor Read-only" by the user sticks. */
const protectedStdlib = new Set<string>();

/**
 * Makes the stdlib file in `editor` read-only for this session (`jacket.stdlib.readOnly`), through
 * VS Code's own command, which changes no setting. It acts on the active editor, so files are
 * protected as they become active.
 */
function protectStdlib(editor: vscode.TextEditor | undefined): void {
  const document = editor?.document;
  if (!document || document.uri.scheme !== "file" || stdlibUri === undefined) return;
  const key = document.uri.toString();
  if (protectedStdlib.has(key)) return;
  const mode = setting<StdlibReadOnly>("stdlib.readOnly", "auto");
  const insensitive = process.platform !== "linux";
  const folders = (vscode.workspace.workspaceFolders ?? []).map((folder) => folder.uri.fsPath);
  if (!protectsStdlib(mode, document.uri.fsPath, vscode.Uri.parse(stdlibUri).fsPath, folders, insensitive)) return;
  protectedStdlib.add(key);
  void vscode.commands.executeCommand("workbench.action.files.setActiveEditorReadonlyInSession");
}

/** Starts the "jai" (the built program) or "jai-compile-time" debugger on the open .jai file, with no launch.json. */
function debugOpenFile(type: "jai" | "jai-compile-time"): Thenable<boolean> | undefined {
  const editor = vscode.window.activeTextEditor;
  if (!editor || editor.document.languageId !== "jai") {
    void vscode.window.showWarningMessage(`Jacket: open the .jai file whose ${type === "jai" ? "program" : "compile-time code"} to debug.`);
    return undefined;
  }
  const configuration = completeConfiguration({}, type, editor.document.fileName, fs.existsSync);
  return vscode.debug.startDebugging(vscode.workspace.getWorkspaceFolder(editor.document.uri), configuration);
}

export async function activate(context: vscode.ExtensionContext): Promise<{ client: () => LanguageClient | undefined }> {
  extensionContext = context;
  log = vscode.window.createOutputChannel("jacket", { log: true });
  serverOutput = vscode.window.createOutputChannel("jacket Language Server", { log: true });
  toolchain = new ToolchainManager(context, log);
  const expansions = new ExpansionDocuments(() => client);
  const debugHost: DebugHost = {
    compiler: () => {
      const found = locate(() => findCompiler(settings(), nodeEnvironment(), installed?.dir));
      if (!found) compilerMissing();
      return found && { path: found.path, env: toolEnvironment() };
    },
    jacket: findJacketTool,
  };
  const compileTimeProvider = new CompileTimeDebugProvider(debugHost);
  const jaiDebugProvider = new JaiDebugProvider(debugHost);
  const tests = new JacketTests({ log, jacket: findJacketTool });
  const programTools: Tools = {
    compiler: () => {
      const found = locate(() => findCompiler(settings(), nodeEnvironment(), installed?.dir));
      if (!found) compilerMissing();
      return found && { path: found.path, env: toolEnvironment() };
    },
    jacket: findJacketTool,
  };
  programs = new ProgramsStatusBar(() => client);

  context.subscriptions.push(
    log,
    serverOutput,
    underlineRelatedNotes(),
    dimDocumentationCode(),
    vscode.workspace.registerTextDocumentContentProvider(EXPANSION_SCHEME, expansions),
    followGeneratedStops(),
    vscode.workspace.registerTextDocumentContentProvider(GENERATED_SCHEME, new GeneratedDocuments(() => client)),
    vscode.workspace.onDidOpenTextDocument((document) => void GeneratedDocuments.onOpen(document)),
    vscode.commands.registerCommand("jacket.restartServer", () => restart(expansions)),
    vscode.commands.registerCommand("jacket.showOutput", () => log.show()),
    programs,
    vscode.commands.registerCommand("jacket.changeIndexing", () => programs.run({ kind: "indexing" })),
    vscode.commands.registerCommand("jacket.checkAllAgain", () => programs.run({ kind: "reload" })),
    vscode.commands.registerCommand("jacket.showPrograms", () => programs.show()),
    vscode.commands.registerCommand("jacket.moveSettings", async () => {
      const moved = await moveSettings();
      void vscode.window.showInformationMessage(moved === 0 ? "Jacket: no jai.* settings are set." : `Jacket: moved ${moved} setting${moved === 1 ? "" : "s"} to jacket.*.`);
    }),
    vscode.commands.registerCommand("jacket.downloadToolchain", async () => {
      const result = await toolchain.download();
      if (result) {
        installed = result;
        const server = locate(() => findServer(settings(), nodeEnvironment(), installed?.dir));
        if (server && server.source !== "toolchain") {
          void vscode.window.showInformationMessage(
            `Jacket: downloaded Jacket ${result.version}. The ${server.source === "setting" ? "configured" : "PATH"} jailsp (${server.path}) still takes precedence.`,
          );
        }
        await restart(expansions);
      }
    }),
    vscode.commands.registerCommand("jacket.runFile", () => runFile(programTools)),
    ...(["build", "check"] as JaicCommand[]).map((command) =>
      vscode.commands.registerCommand(`jacket.${command}File`, async () => {
        const compiler = locate(() => findCompiler(settings(), nodeEnvironment(), installed?.dir));
        await runJaic(command, compiler?.path, toolEnvironment());
      }),
    ),
    tests,
    vscode.debug.registerDebugConfigurationProvider("jai", jaiDebugProvider),
    vscode.debug.registerDebugAdapterDescriptorFactory("jai", jaiDebugProvider),
    vscode.debug.registerDebugConfigurationProvider("jai-compile-time", compileTimeProvider),
    vscode.debug.registerDebugAdapterDescriptorFactory("jai-compile-time", compileTimeProvider),
    followCompileTimeSessions(),
    vscode.commands.registerCommand("jai.debugCompileTime", (argument: ProgramArgument) =>
      vscode.debug.startDebugging(vscode.workspace.getWorkspaceFolder(vscode.Uri.file(argument.file)), compileTimeConfiguration(argument)),
    ),
    vscode.commands.registerCommand("jacket.debugCompileTime", () => debugOpenFile("jai-compile-time")),
    vscode.commands.registerCommand("jacket.debugFile", () => debugOpenFile("jai")),
    vscode.commands.registerCommand("jai.runProgram", (argument: ProgramArgument) => runProgram(argument, programTools)),
    vscode.commands.registerCommand("jai.debugProgram", (argument: ProgramArgument) =>
      vscode.debug.startDebugging(vscode.workspace.getWorkspaceFolder(vscode.Uri.file(argument.file)), debugConfiguration(argument)),
    ),
    vscode.commands.registerCommand("jai.runTest", (argument: LensArgument) => tests.runLens(argument, false)),
    vscode.commands.registerCommand("jai.debugTest", (argument: LensArgument) => tests.runLens(argument, true)),
    vscode.workspace.onDidChangeTextDocument((event) => {
      if (event.contentChanges.length > 0) limitPopups.edited(event.document.uri.toString());
    }),
    vscode.window.onDidChangeActiveTextEditor(protectStdlib),
    vscode.workspace.onDidChangeConfiguration((event) => {
      if (affects(event, "stdlib.readOnly")) {
        protectedStdlib.clear();
        protectStdlib(vscode.window.activeTextEditor);
      }
      if (["server.path", "compiler.path", "toolchain.preferDownloaded", "stdlib.path", "stdlib.prelude"].some((s) => affects(event, s))) {
        void restart(expansions);
      } else if (affects(event)) {
        void schedule(async () => {
          await runningClient()?.sendNotification("workspace/didChangeConfiguration", { settings: { jai: serverSettings() } });
        });
      }
    }),
    // Granting trust makes the workspace's settings (tool paths) count and lets jailsp run
    // compile-time code: a restart starts it trusted, from the settings now in force.
    vscode.workspace.onDidGrantWorkspaceTrust(() => void restart(expansions)),
    { dispose: () => void client?.stop() },
  );

  installed = await toolchain.installed();
  void restart(expansions);
  return { client: () => client };
}

export async function deactivate(): Promise<void> {
  await schedule(async () => {
    await client?.stop();
    client = undefined;
  });
}

// Configuration sends and replacements share one queue: a send must finish before
// its client stops, and overlapping restarts must never create competing clients.
function schedule(action: () => Promise<void>): Promise<void> {
  lifecycle = lifecycle.then(action).catch((error: unknown) => {
    log.error(error instanceof Error ? error.stack ?? error.message : String(error));
  });
  return lifecycle;
}

function restart(expansions: ExpansionDocuments): Promise<void> {
  return schedule(() => replaceServer(expansions));
}

async function replaceServer(expansions: ExpansionDocuments): Promise<void> {
  const old = client;
  client = undefined;
  if (old) {
    // Documents opened as the old server started must not be opened after its `shutdown`.
    await openings.get(old)?.().catch((error: unknown) => log.warn(`stopping jailsp: ${String(error)}`));
    await retire(old, (message) => log.warn(message));
  }
  programs.starting();
  await startServer(expansions);
}

/** Offers a newer toolchain when the PATH one is older than this extension expects. */
async function warnIfStale(server: { path: string; source: string }, expansions: ExpansionDocuments): Promise<void> {
  const stale = await staleToolchain({
    found: server,
    expected: toolchain.version,
    accepted: extensionContext.globalState.get<string[]>(ACCEPTED_KEY, []),
    preferDownloaded: settings().preferToolchain === true,
    probe: probeVersion,
  });
  if (!stale) return;
  log.warn(`${stale.path} is ${stale.version}; expected ${stale.expected}`);
  const download = "Download Latest Toolchain";
  const keep = "Keep Using It";
  const choice = await vscode.window.showWarningMessage(staleMessage(stale), download, keep);
  if (choice === keep) {
    const accepted = extensionContext.globalState.get<string[]>(ACCEPTED_KEY, []);
    await extensionContext.globalState.update(ACCEPTED_KEY, [...accepted, acceptedKey(stale.path, stale.version)]);
  } else if (choice === download) {
    const result = await toolchain.download();
    if (!result) return;
    installed = result;
    await updateSetting("toolchain.preferDownloaded", true, vscode.ConfigurationTarget.Global);
    // The setting change restarts the server; restart explicitly if it was already true.
    await restart(expansions);
  }
}

async function startServer(expansions: ExpansionDocuments): Promise<void> {
  const env = nodeEnvironment();
  let misconfigured = false;
  let server = locate(() => {
    try {
      return findServer(settings(), env, installed?.dir);
    } catch (error) {
      misconfigured = error instanceof MissingConfiguredTool;
      throw error;
    }
  });
  if (server === undefined && !misconfigured) {
    // Nothing configured or on PATH: offer the pinned toolchain release.
    const result = await toolchain.offer(installed);
    if (result) installed = result;
    server = locate(() => findServer(settings(), env, installed?.dir));
  } else if (server?.source === "toolchain" && installed && installed.version !== toolchain.version) {
    // An older download: offer this extension's version; keep using the old one meanwhile.
    void toolchain.offer(installed).then(async (result) => {
      if (result) {
        installed = result;
        await restart(expansions);
      }
    });
  }
  if (server?.source === "path") void warnIfStale(server, expansions);
  if (!server) {
    log.warn("jailsp not found; the language server is not running");
    programs.stopped();
    return;
  }
  log.info(`starting ${server.path} (${server.source})`);

  const serverOptions: ServerOptions = {
    command: server.path,
    transport: TransportKind.stdio,
    options: { env: toolEnvironment() },
  };
  const clientOptions: LanguageClientOptions = {
    // jailsp needs `file://` URIs: unsaved and virtual documents are not sent. A `jacket.toml` is
    // sent too (its problems, key and path completion, hover, dependency hints), and its edits
    // apply to the Jai files when it is saved.
    documentSelector: [
      { scheme: "file", language: "jai" },
      { scheme: "file", pattern: "**/jacket.toml" },
    ],
    outputChannel: serverOutput,
    traceOutputChannel: serverOutput,
    // The stdlib comes from `JAIC_STDLIB`, the project's entry files and module folders from
    // the nearest jacket.toml (else inferred), lint levels from its `[lint]` section. Editor
    // settings go as initialization options and, when they change, as
    // `workspace/didChangeConfiguration` with the whole `jai` section.
    // `handlesUpdates`: this extension words the newer-release notice itself (`offerUpdate`), so
    // jailsp sends `jai/updateAvailable` and no message of its own.
    // `programStatus`: jailsp sends `jai/programs` for the status bar item.
    initializationOptions: () => ({ ...serverSettings(), handlesUpdates: true, programStatus: true }),
    // File watching is registered by jailsp itself (`workspace/didChangeWatchedFiles`).
    middleware: {
      executeCommand: async (command, args, next) => expansions.handle(command, await next(command, args)),
    },
  };
  const next = new LanguageClient("jacket", "jacket", serverOptions, clientOptions);
  next.registerFeature(new NoWorkDoneProgress());
  next.onNotification("jai/compileTimeLimit", (notice: LimitNotice) => void limitPopups.notice(notice));
  next.onNotification("jai/updateAvailable", (update: UpdateAvailable) => void offerUpdate(update, server.source));
  next.onNotification("jai/programs", (status: ProgramStatus) => {
    programs.running(status);
    if (status.stdlib !== undefined && status.stdlib !== stdlibUri) {
      stdlibUri = status.stdlib;
      protectStdlib(vscode.window.activeTextEditor);
    }
  });
  next.onDidChangeState((event) => {
    if (client === next && event.newState === State.Stopped) programs.stopped();
  });
  const opens = next.getFeature(DidOpenTextDocumentNotification.method);
  if (hasPendingOpens(opens)) openings.set(next, orderPendingOpens(opens));
  client = next;
  try {
    await next.start();
    if (client === next) programs.started();
  } catch (error) {
    log.error(`jailsp did not start: ${error instanceof Error ? error.stack ?? error.message : String(error)}`);
    programs.stopped();
    void vscode.window.showErrorMessage(`Jacket: the language server (${server.path}) did not start: ${String(error)}`, "Show Output").then((choice) => {
      if (choice) serverOutput.show();
    });
  }
}

/** Tells the user, once per release, that a newer Jacket exists and how to get it. */
async function offerUpdate(update: UpdateAvailable, source: ServerSource): Promise<void> {
  if (!offeredUpdates.first(update)) return;
  const offer = offerFor(update, source);
  log.info(`Jacket ${update.latest} is available; the server is ${update.current} (${source})`);
  const copy = "Copy Command";
  const choice = await vscode.window.showInformationMessage(offer.text, ...(offer.command ? [copy] : []));
  if (choice === copy && offer.command) await vscode.env.clipboard.writeText(offer.command);
}

/**
 * The `jaifmt` jailsp runs: the setting, else the one found on PATH, next to the compiler or in the
 * downloaded toolchain. A setting that names nothing is passed as written, so jailsp reports it.
 */
function formatterPath(): string {
  try {
    return findFormatter(settings(), nodeEnvironment(), installed?.dir)?.path ?? "";
  } catch (error) {
    if (error instanceof MissingConfiguredTool) return settings().formatterPath ?? "";
    throw error;
  }
}

/** The settings jailsp reads, as `initializationOptions` (the shape of the `jai` section). */
function serverSettings(): {
  completion: { autoImport: boolean; callSnippets: string };
  inlayHints: { closingBraceMinLines: number };
  tests: { codeLens: boolean };
  codeLens: { run: boolean };
  indexing: string;
  formatter: { path: string };
  compileTime: ReturnType<typeof limitSettings>;
  trusted: boolean;
} {
  return {
    completion: {
      autoImport: setting<boolean>("completion.autoImport", true),
      callSnippets: setting<string>("completion.callSnippets", "addParentheses"),
    },
    inlayHints: { closingBraceMinLines: setting<number>("inlayHints.closingBraceMinLines", 25) },
    tests: { codeLens: setting<boolean>("tests.codeLens", true) },
    codeLens: { run: setting<boolean>("codeLens.run", true) },
    // Empty: jailsp asks once per project and keeps the answer.
    indexing: setting<string>("indexing", ""),
    // jailsp answers formatting by running jaifmt; empty: it looks next to itself, then on PATH.
    formatter: { path: formatterPath() },
    // The limits on compile-time code are the user's: machine-scoped, so a workspace cannot raise them.
    compileTime: limitSettings(),
    // Untrusted workspaces: jailsp runs no `#run`, build metaprogram or computed `#insert`.
    trusted: vscode.workspace.isTrusted,
  };
}

function runningClient(): LanguageClient | undefined {
  return client?.isRunning() ? client : undefined;
}
