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

/** The choices of `jai/setIndexing`, as the server's own question words them. */
export const INDEXING: { indexing: Indexing; label: string }[] = [
  { indexing: "all", label: "All programs and tests" },
  { indexing: "programs", label: "Programs only" },
  { indexing: "open", label: "Open files only" },
];

/** The params of `jai/programs`; `indexing` is missing from an older jailsp. */
export interface ProgramStatus {
  checking: boolean;
  programs: Program[];
  indexing?: Indexing;
  /** The server's resident bytes; missing from an older jailsp or where the system does not say. */
  memory?: number;
  /** The most bytes the server may use, when it has a limit. */
  memoryLimit?: number;
  /** How far indexing is; missing from an older jailsp and when nothing is being indexed. */
  progress?: { finished: number; total: number; percentage: number };
}

/** Bytes as `212 MiB`, or `1.5 GiB` from 1 GiB up. */
export function formatMemory(bytes: number): string {
  const mib = bytes / 2 ** 20;
  return mib >= 1024 ? `${(mib / 1024).toFixed(1)} GiB` : `${Math.round(mib)} MiB`;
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

/** What the language status item shows: its text, the popover's detail line, and whether it spins or marks an error. */
export function statusBar(state: ServerState): { text: string; detail: string; busy: boolean; error: boolean } {
  switch (state.kind) {
    case "starting":
      return { text: "jacket", detail: "starting the language server", busy: true, error: false };
    case "stopped":
      return { text: "jacket", detail: "the language server is not running", busy: false, error: true };
    case "running": {
      const { checking, programs, memory, memoryLimit, progress } = state.status;
      const unloaded = programs.filter((p) => p.unloaded).length;
      const parts = [programs.length === 0 ? "no programs" : `${programs.length} ${programs.length === 1 ? "program" : "programs"}${unloaded > 0 ? `, ${unloaded} unloaded` : ""}`];
      parts.push(progress ? `indexing ${progress.percentage}% (${progress.finished}/${progress.total})` : checking ? "checking" : "up to date");
      if (memory !== undefined) parts.push(`${formatMemory(memory)}${memoryLimit ? ` of ${formatMemory(memoryLimit)}` : ""}`);
      const text = ["jacket", ...(progress ? [`indexing ${progress.percentage}%`] : []), ...(memory !== undefined ? [formatMemory(memory)] : [])].join(" • ");
      return { text, detail: parts.join(" • "), busy: checking || progress !== undefined, error: false };
    }
  }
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
    if (indexing) items.push({ label: "$(list-filter) Checked in the Background", description: indexing.label, action: { kind: "indexing" } });
  }
  items.push({ label: "$(debug-restart) Restart Language Server", action: { kind: "restart" } });
  items.push({ label: "$(output) Show Output", action: { kind: "log" } });
  return items;
}

function fileName(uri: string): string {
  return decodeURIComponent(uri.slice(uri.lastIndexOf("/") + 1));
}
