// Which "jai" launches `jacket debug` serves, and how it is started. Pure, so the unit tests can
// load it without the editor.
import * as path from "node:path";
import type { Via } from "./compileTimeDebug";

/** The parts of a "jai" launch configuration that choose the debugger. */
export interface NativeConfiguration {
  file?: string;
  via?: Via;
  target?: string;
  projectRoot?: string;
  /** Where CodeLLDB's build writes the executable; naming it chooses CodeLLDB. */
  program?: string;
  /** The `jacket test` flags that select one test of `projectRoot`, which is then what is debugged. */
  testSelection?: string[];
}

/** `jacket debug [target]` or `jacket debug --test`, run in the project's folder. */
export interface JacketDebug {
  target?: string;
  projectRoot: string;
  testSelection?: string[];
}

/** The nearest folder at or above `folder` that has a `jacket.toml`. */
export function projectRootOf(folder: string, exists: (candidate: string) => boolean): string | undefined {
  for (let at = folder; ; at = path.dirname(at)) {
    if (exists(path.join(at, "jacket.toml"))) return at;
    if (path.dirname(at) === at) return undefined;
  }
}

/**
 * The `jacket debug` a configuration stands for, on Linux and macOS: in the folder of the file's
 * `jacket.toml`, else the file's own. Undefined leaves it to CodeLLDB: Windows, or a configuration
 * naming `program`.
 */
export function jacketDebug(config: NativeConfiguration, platform: NodeJS.Platform, exists: (candidate: string) => boolean): JacketDebug | undefined {
  if (platform === "win32" || config.program !== undefined) return undefined;
  if (config.testSelection !== undefined) {
    return config.projectRoot === undefined ? undefined : { projectRoot: config.projectRoot, testSelection: config.testSelection };
  }
  const target = config.target ?? config.file;
  if (config.via === "project" || config.via === "script") {
    const projectRoot = config.projectRoot ?? (target === undefined ? undefined : path.dirname(target));
    return projectRoot === undefined ? undefined : { ...(target === undefined ? {} : { target }), projectRoot };
  }
  if (target === undefined) return undefined;
  const folder = path.dirname(target);
  return { target, projectRoot: config.projectRoot ?? projectRootOf(folder, exists) ?? folder };
}

/**
 * What F5 debugs with no launch.json in a jacket project: the project, as `jacket run` would run
 * it, unless the file in the editor (`open`, holding `text`) has a `main` of its own, such as an
 * example. `folder` is the workspace's.
 */
export function projectConfiguration(
  open: string | undefined,
  folder: string | undefined,
  platform: NodeJS.Platform,
  exists: (candidate: string) => boolean,
  text = "",
): { type: "jai"; request: "launch"; name: string; via: "project"; projectRoot: string } | undefined {
  // The open file is then the program: `completeConfiguration` names it.
  if (open?.endsWith(".jai") && /^main[ \t]*::/m.test(text)) return undefined;
  const start = open === undefined ? folder : path.dirname(open);
  const root = start === undefined || platform === "win32" ? undefined : projectRootOf(start, exists);
  return root === undefined ? undefined : { type: "jai", request: "launch", name: `Debug ${path.basename(root)}`, via: "project", projectRoot: root };
}

/** The arguments of `jacket` for a session: the adapter speaks the protocol on its standard streams. */
export function jacketDebugArguments(debug: JacketDebug, extra: readonly string[]): string[] {
  if (debug.testSelection !== undefined) return ["debug", "--test", ...debug.testSelection, ...extra];
  return ["debug", ...(debug.target === undefined ? [] : [debug.target]), ...extra];
}

/** What to say when the arguments of `jacket.<settingName>` (`extra`) optimize the build that is about to be debugged. */
export function optimizedWarning(extra: readonly string[], settingName = "run.arguments"): string | undefined {
  const end = extra.indexOf("--");
  const flag = extra.slice(0, end < 0 ? extra.length : end).find((argument) => /^(-O[123]|-release)$/.test(argument));
  return flag === undefined ? undefined : `Jacket: the build is optimized, so variables and breakpoints may be missing: remove ${flag} from jacket.${settingName} to debug.`;
}
