// The "jai-compile-time" debug type: a debugger for the code the compiler runs (`#run`, a
// metaprogram, a build script). Pure, so the unit tests can load it without the editor.
import * as path from "node:path";

/** How the code is started: `jaic` on the file, or `jacket build` on a project entry or a build script. */
export type Via = "file" | "project" | "script";

/** What the user writes in launch.json for `"type": "jai-compile-time"`. */
export interface CompileTimeConfiguration {
  file?: string;
  via?: Via;
  target?: string;
  projectRoot?: string;
  /** Extra compiler arguments, after the ones the debugger adds. */
  args?: string[];
  /** The name of another launch configuration to start once the compile ends without an error. */
  followWith?: string;
  [key: string]: unknown;
}

/** The tool to start as the debug adapter: it speaks the Debug Adapter Protocol on its standard streams. */
export interface AdapterCommand {
  tool: "jaic" | "jacket";
  args: string[];
  cwd: string;
}

/**
 * `jaic FILE -debug_compile_time=stdio` for a file, `jacket build TARGET --debug-meta=stdio` for a
 * project entry or a build script. The compiler's own output arrives as debug console output.
 */
export function adapterCommand(config: CompileTimeConfiguration, file: string, extra: readonly string[]): AdapterCommand {
  const user = config.args ?? [];
  if (config.via === "project" || config.via === "script") {
    return {
      tool: "jacket",
      args: ["build", config.target ?? file, "--debug-meta=stdio", ...extra, ...user],
      cwd: config.projectRoot ?? path.dirname(file),
    };
  }
  return { tool: "jaic", args: [file, "-debug_compile_time=stdio", ...extra, ...user], cwd: path.dirname(file) };
}

/** The configuration that attaches to a compiler waiting for a debugger on a port (`JAIC_DEBUG_ADDRESS_FILE` has what it needs). */
export function attachConfiguration(report: string, name: string): { type: string; request: string; name: string; port: number; token: string } | undefined {
  let found: { port?: unknown; token?: unknown };
  try {
    found = JSON.parse(report);
  } catch {
    return undefined;
  }
  if (typeof found.port !== "number" || typeof found.token !== "string") return undefined;
  return { type: "jai-compile-time", request: "attach", name, port: found.port, token: found.token };
}

/** The configuration to start next: only when the compile-time session ended without an error and the configuration asks for one. */
export function followOn(config: CompileTimeConfiguration, exitCode: number | undefined): string | undefined {
  return exitCode === 0 && typeof config.followWith === "string" && config.followWith.length > 0 ? config.followWith : undefined;
}

/** The launch configuration that debugs the compile-time code of a program (the Debug lens's counterpart). */
export function compileTimeConfiguration(program: { file: string; via: Via; target: string; projectRoot: string }): CompileTimeConfiguration & { type: string; request: string; name: string } {
  return {
    type: "jai-compile-time",
    request: "launch",
    name: `Debug compile time of ${path.basename(program.target)}`,
    file: program.file,
    via: program.via,
    target: program.target,
    projectRoot: program.projectRoot,
  };
}

/** How a file is started: `jaic` on it, `jacket build` on a build script, or `jacket build` in the folder of the project whose build script sits beside it. */
export function launchMode(file: string, exists: (candidate: string) => boolean): { via: Via; target: string; projectRoot: string } {
  const folder = path.dirname(file);
  if (path.basename(file) === "build.jai") return { via: "script", target: file, projectRoot: folder };
  if (exists(path.join(folder, "build.jai"))) return { via: "project", target: file, projectRoot: folder };
  return { via: "file", target: file, projectRoot: folder };
}

/**
 * What VS Code hands a provider when there is no launch.json: an empty configuration. It is
 * completed from the open file (type, request, name, file and how to start it); a configuration
 * that names its type is the user's own and only gets the missing request, name and file.
 */
export function completeConfiguration(
  config: { type?: string; [key: string]: unknown },
  type: "jai" | "jai-compile-time",
  file: string | undefined,
  exists: (candidate: string) => boolean,
): { type: string; request: string; name: string; [key: string]: unknown } {
  const what = type === "jai" ? "Debug" : "Debug compile time of";
  const empty = config.type === undefined;
  // The editor's file is only one to debug if it is Jai (a `launch.json` often has the focus), and
  // a configuration that names a project or a build script already says what to build.
  const named = type === "jai" && (config.via === "project" || config.via === "script");
  const open = !named && file?.endsWith(".jai") ? file : undefined;
  const target = typeof config.file === "string" ? config.file : open;
  const found: { via?: Via; target?: string; projectRoot?: string } = empty && target ? launchMode(target, exists) : {};
  // For a file alone, `jacket debug` looks for the `jacket.toml` above it: its folder is not the project's.
  const mode = type === "jai" && found.via === "file" ? { via: found.via, target: found.target } : found;
  return {
    type,
    request: "launch",
    name: target ? `${what} ${path.basename(target)}` : what,
    ...(target ? { file: target } : {}),
    ...mode,
    ...config,
  };
}
