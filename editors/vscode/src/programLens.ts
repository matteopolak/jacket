// The "Run" and "Debug" lenses over a program's `main` (`crates/jai-language-server/src/run_lenses.rs`):
// what each command builds and runs. Pure, so the unit tests can load it without the editor.
import * as path from "node:path";
import { jaicArguments } from "./jaicArguments";

/** How the server found the program to be built: the file alone, a `jacket.toml` entry, or a build script that adds it. */
export type Via = "file" | "project" | "script";

/** The argument of `jai.runProgram` and `jai.debugProgram`. */
export interface ProgramArgument {
  uri: string;
  /** The file the lens is in. */
  file: string;
  via: Via;
  /** What the compiler is given: the build script when there is one, else `file`. */
  target: string;
  /** The folder of the `jacket.toml` that configures the project, else the file's. */
  projectRoot: string;
}

/** A tool to start, its arguments and its working folder. */
export interface Invocation {
  tool: "jaic" | "jacket";
  args: string[];
  cwd: string;
}

/**
 * Runs the program. A file nothing else builds is interpreted as "Run File" does; a project entry
 * or a build script goes through `jacket run`, which builds it with the project's settings and runs
 * the executable the build wrote.
 */
export function runInvocation(program: ProgramArgument, extra: readonly string[]): Invocation {
  if (program.via === "file") {
    return { tool: "jaic", args: jaicArguments("run", program.file, extra), cwd: path.dirname(program.file) };
  }
  return { tool: "jacket", args: ["run", program.target, ...extra], cwd: program.projectRoot };
}

/** The "jai" launch configuration that debugs the program (see `debug.ts`). */
export function debugConfiguration(program: ProgramArgument): { type: string; request: string; name: string; [key: string]: string } {
  return {
    type: "jai",
    request: "launch",
    name: `Debug ${path.basename(program.file)}`,
    file: program.file,
    via: program.via,
    target: program.target,
    projectRoot: program.projectRoot,
  };
}
