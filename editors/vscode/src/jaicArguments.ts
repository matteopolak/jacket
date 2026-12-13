// The `jaic` command line of "Build File" and "Check File". Pure, so the unit tests can load it without the editor.

export type JaicCommand = "build" | "check";

/** The mode option each command passes to `jaic`: building is the default. */
const modeOption: Record<JaicCommand, string[]> = { build: [], check: ["-check"] };

/** The `jaic` arguments for a command on `file`. */
export function jaicArguments(command: JaicCommand, file: string, extra: readonly string[]): string[] {
  return [file, ...modeOption[command], ...extra];
}
