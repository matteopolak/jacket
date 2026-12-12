// The language server's programs as `jai/programs` reports them, and what the status bar item,
// its hover popover and the Show Programs menu show for them. It does not import `vscode`, so it runs in the unit tests;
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
  { indexing: "all", label: "Everything, tests included" },
  { indexing: "programs", label: "Programs, not tests" },
  { indexing: "open", label: "Only open files" },
];

/** The params of `jai/programs`; `indexing` is missing from an older jailsp. */
export interface ProgramStatus {
  checking: boolean;
  programs: Program[];
  indexing?: Indexing;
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

/** The status bar item's text (with its icon) and tooltip. */
export function statusBar(state: ServerState): { text: string; tooltip: string } {
  switch (state.kind) {
    case "starting":
      return { text: "$(sync~spin) jacket", tooltip: "jacket: starting the language server" };
    case "stopped":
      return { text: "$(circle-slash) jacket", tooltip: "jacket: the language server is not running" };
    case "running": {
      const { checking, programs } = state.status;
      const unloaded = programs.filter((p) => p.unloaded).length;
      const loaded = programs.length - unloaded;
      let tooltip = `jacket: ${checking ? "checking" : "up to date"}`;
      if (programs.length > 0) tooltip += ` (${loaded} ${loaded === 1 ? "program" : "programs"}${unloaded > 0 ? `, ${unloaded} unloaded` : ""})`;
      return { text: checking ? "$(sync~spin) jacket" : "$(check) jacket", tooltip };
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

/** The command a popover link runs; its argument is the link's `Action`. */
export const ACTION_COMMAND = "jai.programAction";

/** A Markdown link that runs `action` when clicked. */
function link(label: string, action: Action, title?: string): string {
  const args = encodeURIComponent(JSON.stringify([action]));
  return `[${label}](command:${ACTION_COMMAND}?${args}${title ? ` "${title.replace(/"/g, "'")}"` : ""})`;
}

/**
 * The status bar item's hover popover, as trusted Markdown with theme icons: the state, each program
 * with its buttons, then the menu's other entries, every one a link that runs its action.
 */
export function popover(state: ServerState, relative: (uri: string) => string): string {
  const lines = [`**${statusBar(state).tooltip.replace(/^jacket: /, "jacket · ")}**`];
  for (const item of menu(state, relative)) {
    if (item.separator) {
      lines.push(item.label ? `\n**${item.label}**` : "\n---");
      continue;
    }
    if (!item.action) continue;
    let line = link(item.label, item.action, item.description);
    if (item.description) line += ` — ${item.description.replace(/[\\`*_[\]]/g, "\\$&")}`;
    for (const button of item.buttons ?? []) line += ` ${link(`$(${button.icon})`, button.action, button.tooltip)}`;
    lines.push(line);
  }
  return lines.join("\n\n");
}

function fileName(uri: string): string {
  return decodeURIComponent(uri.slice(uri.lastIndexOf("/") + 1));
}
