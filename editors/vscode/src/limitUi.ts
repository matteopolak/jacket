// The VS Code side of `limitPopups.ts`: the message with its buttons, and the settings it edits.
import * as vscode from "vscode";
import { setting, updateSetting } from "./settings";
import { BUDGET_SETTING, DEFAULT_BUDGET, DEFAULT_TIME, TIME_SETTING, type Choice, type LimitKind, type LimitNotice, type LimitUi } from "./limitPopups";

const settingOf = (kind: LimitKind): string => (kind === "budget" ? BUDGET_SETTING : TIME_SETTING);

/** The limits as `initializationOptions` carries them to the server. */
export function limitSettings(): { evaluationBudget: number; checkTimeLimit: number; costLensSteps: number; limitNotices: boolean; runInEditor: boolean } {
  return {
    // Machine-scoped settings: VS Code does not read a workspace's value for them.
    evaluationBudget: setting<number>(BUDGET_SETTING, DEFAULT_BUDGET),
    checkTimeLimit: setting<number>(TIME_SETTING, DEFAULT_TIME),
    costLensSteps: setting<number>("compileTime.costLensSteps", 1_000_000),
    limitNotices: true,
    runInEditor: setting<boolean>("compileTime.runInEditor", true),
  };
}

export const vscodeLimitUi: LimitUi = {
  async ask(text: string, choices: Choice[]): Promise<Choice | undefined> {
    return vscode.window.showWarningMessage(text, ...choices);
  },
  async setLimit(kind: LimitKind, value: number): Promise<void> {
    await updateSetting(settingOf(kind), value, vscode.ConfigurationTarget.Global);
  },
  currentLimit(kind: LimitKind): number {
      return kind === "budget" ? setting<number>(BUDGET_SETTING, DEFAULT_BUDGET) : setting<number>(TIME_SETTING, DEFAULT_TIME);
  },
  async showCosts(notice: LimitNotice): Promise<void> {
    await vscode.commands.executeCommand("jai.showCompileTimeCosts", { uri: notice.uri, position: notice.range.start });
  },
  async openSettings(kind: LimitKind): Promise<void> {
    await vscode.commands.executeCommand("workbench.action.openSettings", `jacket.${settingOf(kind)}`);
  },
  place(notice: LimitNotice): string {
    return `${vscode.workspace.asRelativePath(vscode.Uri.parse(notice.uri))}:${notice.range.start.line + 1}`;
  },
};
