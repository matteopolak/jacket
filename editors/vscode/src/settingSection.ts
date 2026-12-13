// Which of `jacket.<key>` and its deprecated `jai.<key>` name answers a setting.

/** The values of a setting at each scope, as `inspect` reports them. */
export type Inspected = {
  globalValue?: unknown;
  workspaceValue?: unknown;
  workspaceFolderValue?: unknown;
  globalLanguageValue?: unknown;
  workspaceLanguageValue?: unknown;
  workspaceFolderLanguageValue?: unknown;
};

const SCOPES = [
  "globalValue",
  "workspaceValue",
  "workspaceFolderValue",
  "globalLanguageValue",
  "workspaceLanguageValue",
  "workspaceFolderLanguageValue",
] as const;

/** Whether the user set the setting at any scope. */
export function isSet(inspected: Inspected | undefined): boolean {
  return inspected !== undefined && SCOPES.some((scope) => inspected[scope] !== undefined);
}

/** Which section answers: `jacket`, unless only the deprecated `jai` name is set. */
export function sectionFor(current: Inspected | undefined, old: Inspected | undefined): "jacket" | "jai" {
  return !isSet(current) && isSet(old) ? "jai" : "jacket";
}
