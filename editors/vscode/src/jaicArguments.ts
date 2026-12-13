// The `jaic` command line of "Run File", "Build File" and "Check File". Pure, so the unit tests can load it without the editor.

export type JaicCommand = "run" | "build" | "check";

/** The mode option each command passes to `jaic`: running interprets, building is the default. */
const modeOption: Record<JaicCommand, string[]> = { run: ["-interp"], build: [], check: ["-check"] };

/** The `jaic` arguments for a command on `file`. */
export function jaicArguments(command: JaicCommand, file: string, extra: readonly string[]): string[] {
  return [file, ...modeOption[command], ...extra];
}
