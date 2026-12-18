// The language server's programs as `jai/programs` reports them, and what the status bar item,
// its popover and the Show Programs menu show for them. It does not import `vscode`, so it runs in the unit tests;
// `programsUi.ts` is the VS Code side.

/** A program of the workspace, by its entry file. An unloaded one is not checked until asked. */
export interface Program {
  uri: string;
  unloaded: boolean;
}

/** Which programs the server checks while nobody asks about them. */
export type Indexing = "all" | "programs" | "open";

/** The choices of `jai/setIndexing`, as the server's own question words them, the default first. */
export const INDEXING: { indexing: Indexing; label: string }[] = [
  { indexing: "programs", label: "Programs only" },
  { indexing: "all", label: "All programs and tests" },
  { indexing: "open", label: "Open files only" },
];

/** The question the first-run notification and Change Background Checking ask. */
export const INDEXING_QUESTION =
  "What should jacket check in the background? With open files only, files you have not opened show no errors or lints. Change it later with the `indexing` setting or the status bar.";

/** The buttons of that question, in order, with the current choice marked. */
export function indexingButtons(current: Indexing | undefined): { indexing: Indexing; label: string }[] {
  return INDEXING.map((i) => ({ indexing: i.indexing, label: i.indexing === current ? `${i.label} (current)` : i.label }));
}

/** The params of `jai/programs`; `indexing` is missing from an older jailsp. */
export interface ProgramStatus {
  checking: boolean;
  programs: Program[];
  indexing?: Indexing;
  /** The bytes the server holds, in RAM, compressed or swapped; missing from an older jailsp or where the system does not say. */
  memory?: number;
  /** The part of `memory` in RAM now; missing from an older jailsp (which sent its resident bytes as `memory`). */
  memoryResident?: number;
  /** The most bytes the server may use, when it has a limit. */
  memoryLimit?: number;
  /** The standard library folder the server reads, as a URI; missing from an older jailsp. */
  stdlib?: string;
  /**
   * How far indexing is; missing from an older jailsp and when nothing is being indexed. `percentage`
   * is missing when it cannot be measured (compile-time code is running), and `message` says what the
   * compiler is doing; an older jailsp always sends the percentage and no message.
   */
  progress?: { finished: number; total: number; percentage?: number; message?: string };
}

/** Bytes as `212 MiB`, or `1.5 GiB` from 1 GiB up. */
export function formatMemory(bytes: number): string {
  const mib = bytes / 2 ** 20;
  return mib >= 1024 ? `${(mib / 1024).toFixed(1)} GiB` : `${Math.round(mib)} MiB`;
}

/** Whether the memory in RAM differs enough from what is held (more than about 10%) to show both. */
function showsResident(memory: number, resident: number | undefined): resident is number {
  return resident !== undefined && Math.abs(memory - resident) > memory * 0.1;
}

/** The memory as the status text shows it: `858 MiB (15 MiB active)`, or `858 MiB` when the two are within about 10%. */
export function memoryText({ memory, memoryResident }: ProgramStatus): string | undefined {
  if (memory === undefined) return undefined;
  return showsResident(memory, memoryResident) ? `${formatMemory(memory)} (${formatMemory(memoryResident)} active)` : formatMemory(memory);
}

/** The memory as the tooltip says it, with the limit when there is one and what the two numbers mean when both show. */
export function memoryDetail({ memory, memoryResident, memoryLimit }: ProgramStatus): string | undefined {
  if (memory === undefined) return undefined;
  const limit = memoryLimit ? ` of ${formatMemory(memoryLimit)}` : "";
  if (!showsResident(memory, memoryResident)) return `${formatMemory(memory)}${limit}`;
  return `${formatMemory(memory)}${limit} held, ${formatMemory(memoryResident)} in RAM now; the rest is compressed or swapped by the OS`;
}

/** The language server as the status bar shows it. */
export type ServerState = { kind: "starting" } | { kind: "stopped" } | { kind: "running"; status: ProgramStatus };

/** What picking an item, or one of its buttons, does. */
export type Action =
  | { kind: "open"; uri: string }
  | { kind: "reload"; uri?: string }
  | { kind: "unload"; uri: string }
  | { kind: "indexing" }
  | { kind: "restart" }
  | { kind: "log" };

export interface Button {
  icon: string;
  tooltip: string;
  action: Action;
}

export interface MenuItem {
  label: string;
  description?: string;
  /** A heading between groups, which cannot be picked. */
  separator?: boolean;
  action?: Action;
  buttons?: Button[];
}

/** What the status bar item shows: its text (with the icon for the state) and the one-line summary its tooltip starts with. */
export function statusBar(state: ServerState): { text: string; detail: string } {
  switch (state.kind) {
    case "starting":
      return { text: "$(sync~spin) jacket", detail: "starting the language server" };
    case "stopped":
      return { text: "$(circle-slash) jacket", detail: "the language server is not running" };
    case "running": {
      const { checking, programs, progress } = state.status;
      const memory = memoryText(state.status);
      const memoryTip = memoryDetail(state.status);
      const unloaded = programs.filter((p) => p.unloaded).length;
      const parts = [programs.length === 0 ? "no programs" : `${programs.length} ${programs.length === 1 ? "program" : "programs"}${unloaded > 0 ? `, ${unloaded} unloaded` : ""}`];
      parts.push(progress ? indexingDetail(progress) : checking ? "checking" : "up to date");
      if (memoryTip !== undefined) parts.push(memoryTip);
      const busy = checking || progress !== undefined;
      const text = [`${busy ? "$(sync~spin) " : "$(check) "}jacket`, ...(progress ? [progress.percentage === undefined ? "indexing" : `indexing ${progress.percentage}%`] : []), ...(memory !== undefined ? [memory] : [])].join(" • ");
      return { text, detail: parts.join(" • ") };
    }
  }
}

/** What the tooltip says of indexing: the number when there is one, then what the compiler is doing. */
function indexingDetail(progress: NonNullable<ProgramStatus["progress"]>): string {
  const count = progress.percentage === undefined ? "indexing" : `indexing ${progress.percentage}% (${progress.finished}/${progress.total})`;
  return progress.message ? `${count}: ${progress.message}` : count;
}

/** The menu the status bar item opens: the programs, then what applies to all of them. */
export function menu(state: ServerState, relative: (uri: string) => string): MenuItem[] {
  const programs = state.kind === "running" ? state.status.programs : [];
  const items: MenuItem[] = [];
  if (programs.length > 0) {
    items.push({ label: "Programs", separator: true });
    for (const program of programs) {
      const reload: Button = { icon: "refresh", tooltip: program.unloaded ? "Load" : "Check Again", action: { kind: "reload", uri: program.uri } };
      const unload: Button = { icon: "close", tooltip: "Unload", action: { kind: "unload", uri: program.uri } };
      items.push({
        label: `$(file-code) ${fileName(program.uri)}`,
        description: program.unloaded ? `${relative(program.uri)} · unloaded` : relative(program.uri),
        action: { kind: "open", uri: program.uri },
        buttons: program.unloaded ? [reload] : [reload, unload],
      });
    }
    items.push({ label: "", separator: true });
  }
  if (state.kind === "running") {
    items.push({ label: "$(refresh) Check All Programs Again", action: { kind: "reload" } });
    const indexing = INDEXING.find((i) => i.indexing === state.status.indexing);
    if (indexing) items.push({ label: "$(list-filter) Change Background Checking…", description: indexing.label, action: { kind: "indexing" } });
  }
  items.push({ label: "$(debug-restart) Restart Language Server", action: { kind: "restart" } });
  items.push({ label: "$(output) Show Output", action: { kind: "log" } });
  return items;
}

function fileName(uri: string): string {
  return decodeURIComponent(uri.slice(uri.lastIndexOf("/") + 1));
}
