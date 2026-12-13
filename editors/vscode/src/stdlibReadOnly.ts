// Whether a file of the installed standard library opens read-only. It does not import `vscode`, so
// it runs in the unit tests; `extension.ts` applies the answer.

/** `jacket.stdlib.readOnly`: `auto` protects the stdlib unless an open folder contains it. */
export type StdlibReadOnly = "auto" | "always" | "never";

/** Backslashes as slashes, no trailing slash, lower case when `insensitive`. */
function normal(path: string, insensitive: boolean): string {
  const slashed = path.replace(/\\/g, "/").replace(/\/+$/, "");
  return insensitive ? slashed.toLowerCase() : slashed;
}

/** Whether `path` is `folder` or below it. `insensitive`: compare without case (Windows, macOS). */
export function withinFolder(path: string, folder: string, insensitive = false): boolean {
  const p = normal(path, insensitive);
  const f = normal(folder, insensitive);
  return p === f || p.startsWith(`${f}/`);
}

/**
 * Whether `file` opens read-only: it is under the stdlib folder `stdlib` and the setting `mode`
 * asks for it. With `auto`, a stdlib that contains an open workspace folder, or is contained in
 * one, stays editable (someone is working on it). Nothing is protected when `stdlib` is unknown.
 *
 * ```
 * protectsStdlib("auto", "/opt/j/stdlib/Basic/module.jai", "/opt/j/stdlib", ["/work/app"]); // true
 * ```
 */
export function protectsStdlib(
  mode: StdlibReadOnly,
  file: string,
  stdlib: string | undefined,
  folders: string[],
  insensitive = false,
): boolean {
  if (mode === "never" || stdlib === undefined || !withinFolder(file, stdlib, insensitive)) return false;
  if (mode === "always") return true;
  return !folders.some((folder) => withinFolder(stdlib, folder, insensitive) || withinFolder(folder, stdlib, insensitive));
}
