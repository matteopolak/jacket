// The VS Code side of `programs.ts`: the status bar item and the Show Programs menu.
import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";
import { type Action, type Button, INDEXING_QUESTION, type MenuItem, type ProgramStatus, type ServerState, indexingButtons, menu, statusBar } from "./programs";

type ActionButton = vscode.QuickInputButton & { action: Action };
type PickItem = vscode.QuickPickItem & { action?: Action; buttons?: ActionButton[] };

/** What the picker shows of a server state, so the items are rebuilt only when it changes. */
function programsKey(state: ServerState): string {
  return JSON.stringify(state.kind === "running" ? state.status.programs : state.kind);
}

/** A program's path relative to the workspace folder it is in. */
function relativePath(uri: string): string {
  return vscode.workspace.asRelativePath(vscode.Uri.parse(uri));
}

const LINK_COMMANDS = ["jacket.showPrograms", "jacket.checkAllAgain", "jacket.changeIndexing", "jacket.restartServer", "jacket.showOutput"];
/** The command links under the tooltip's summary, one per line: the programs' actions, then the server's. */
const LINKS = [
  "$(list-unordered) [Show programs…](command:jacket.showPrograms)",
  "$(refresh) [Check all again](command:jacket.checkAllAgain)",
  "$(settings-gear) [Change background checking…](command:jacket.changeIndexing)",
  "---",
  "$(debug-restart) [Restart](command:jacket.restartServer)",
  "$(output) [Show output](command:jacket.showOutput)",
]
  .map((line) => (line === "---" ? "\n---\n" : `${line}  \n`))
  .join("");

export class ProgramsStatusBar implements vscode.Disposable {
  private readonly item = vscode.window.createStatusBarItem("jacket.programs", vscode.StatusBarAlignment.Left);
  private state: ServerState = { kind: "starting" };
  private picker: vscode.QuickPick<PickItem> | undefined;

  constructor(private readonly client: () => LanguageClient | undefined) {
    this.item.name = "jacket";
    this.item.command = "jacket.showPrograms";
    this.item.show();
    this.render();
  }

  starting(): void {
    this.set({ kind: "starting" });
  }

  /** The server answered `initialize`. One without `jai/programs` (an older jailsp) sends no status. */
  started(): void {
    if (this.state.kind === "starting") this.running({ checking: false, programs: [] });
  }

  stopped(): void {
    this.set({ kind: "stopped" });
  }

  running(status: ProgramStatus): void {
    this.set({ kind: "running", status });
  }

  /** Opens the menu; it stays open while a program's button is pressed, and follows the server. */
  show(): void {
    this.picker?.dispose();
    const picker = vscode.window.createQuickPick<PickItem>();
    picker.title = "jacket";
    picker.placeholder = "Open a program's entry file";
    picker.items = this.items();
    picker.onDidTriggerItemButton((event) => void this.run((event.button as ActionButton).action));
    picker.onDidAccept(() => {
      const action = picker.selectedItems[0]?.action;
      picker.hide();
      if (action) void this.run(action);
    });
    picker.onDidHide(() => {
      picker.dispose();
      if (this.picker === picker) this.picker = undefined;
    });
    this.picker = picker;
    picker.show();
  }

  dispose(): void {
    this.picker?.dispose();
    this.item.dispose();
  }

  private set(state: ServerState): void {
    const changed = programsKey(state) !== programsKey(this.state);
    this.state = state;
    this.render();
    // Rebuilding the items moves the selection: only when what they show changed.
    if (this.picker && changed) this.picker.items = this.items();
  }

  private render(): void {
    const { text, detail } = statusBar(this.state);
    const tooltip = new vscode.MarkdownString(`${detail}\n\n${LINKS}`);
    tooltip.isTrusted = { enabledCommands: LINK_COMMANDS };
    tooltip.supportThemeIcons = true;
    this.item.text = text;
    this.item.tooltip = tooltip;
  }

  private items(): PickItem[] {
    return menu(this.state, relativePath).map((item: MenuItem): PickItem => {
      if (item.separator) return { label: item.label, kind: vscode.QuickPickItemKind.Separator };
      return {
        label: item.label,
        description: item.description,
        action: item.action,
        buttons: item.buttons?.map((button: Button): ActionButton => ({ iconPath: new vscode.ThemeIcon(button.icon), tooltip: button.tooltip, action: button.action })),
      };
    });
  }

  /** Runs what a menu item stands for. */
  async run(action: Action): Promise<void> {
    switch (action.kind) {
      case "open":
        await vscode.window.showTextDocument(vscode.Uri.parse(action.uri));
        return;
      case "reload":
        await this.client()?.sendNotification("jai/reloadPrograms", action.uri ? { uri: action.uri } : {});
        return;
      case "unload":
        await this.client()?.sendNotification("jai/unloadProgram", { uri: action.uri });
        return;
      case "indexing": {
        const current = this.state.kind === "running" ? this.state.status.indexing : undefined;
        const buttons = indexingButtons(current);
        const answer = await vscode.window.showInformationMessage(INDEXING_QUESTION, ...buttons.map((button) => button.label));
        const picked = buttons.find((button) => button.label === answer);
        if (picked) await this.client()?.sendNotification("jai/setIndexing", { indexing: picked.indexing });
        return;
      }
      case "restart":
        await vscode.commands.executeCommand("jacket.restartServer");
        return;
      case "log":
        await vscode.commands.executeCommand("jacket.showOutput");
        return;
    }
  }
}
