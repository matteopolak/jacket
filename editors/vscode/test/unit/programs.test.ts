import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { type ProgramStatus, type ServerState, formatMemory, menu, popover, statusBar } from "../../src/programs";

const running = (status: ProgramStatus): ServerState => ({ kind: "running", status });
const relative = (uri: string) => uri.replace("file:///w/", "");
const args = (action: object) => encodeURIComponent(JSON.stringify([action]));
const status: ProgramStatus = {
  checking: false,
  programs: [
    { uri: "file:///w/main.jai", unloaded: false },
    { uri: "file:///w/tools/my%20build.jai", unloaded: true },
  ],
  indexing: "programs",
};

describe("status bar", () => {
  it("spins while the server starts or checks", () => {
    assert.equal(statusBar({ kind: "starting" }).text, "$(sync~spin) jacket");
    assert.equal(statusBar(running({ ...status, checking: true })).text, "$(sync~spin) jacket");
    assert.equal(statusBar(running(status)).text, "$(check) jacket");
    assert.equal(statusBar({ kind: "stopped" }).text, "$(circle-slash) jacket");
  });

  it("counts the programs, and the unloaded ones apart", () => {
    assert.equal(statusBar(running(status)).tooltip, "jacket: up to date (1 program, 1 unloaded)");
    assert.equal(statusBar(running({ checking: true, programs: [] })).tooltip, "jacket: checking");
  });
});

describe("memory", () => {
  it("is MiB below a GiB and GiB with one decimal above", () => {
    assert.equal(formatMemory(212 * 2 ** 20), "212 MiB");
    assert.equal(formatMemory(1023.4 * 2 ** 20), "1023 MiB");
    assert.equal(formatMemory(1.5 * 2 ** 30), "1.5 GiB");
    assert.equal(formatMemory(4 * 2 ** 30), "4.0 GiB");
  });

  it("follows the status bar text after a bullet, and the limit is in the tooltip only", () => {
    const sized = { ...status, memory: 212 * 2 ** 20, memoryLimit: 2 ** 32 };

    assert.equal(statusBar(running(sized)).text, "$(check) jacket • 212 MiB");
    assert.equal(statusBar(running({ ...sized, checking: true })).text, "$(sync~spin) jacket • 212 MiB");
    assert.equal(statusBar(running(sized)).tooltip, "jacket: up to date (1 program, 1 unloaded) · 212 MiB of 4.0 GiB");
    assert.equal(statusBar(running({ ...status, memory: 2 ** 20 })).tooltip, "jacket: up to date (1 program, 1 unloaded) · 1 MiB");
  });
});

describe("menu", () => {
  it("lists the programs with their buttons, then what applies to all", () => {
    const items = menu(running(status), relative);

    assert.deepEqual(
      items.map((i) => i.label),
      [
        "Programs",
        "$(file-code) main.jai",
        "$(file-code) my build.jai",
        "",
        "$(refresh) Check All Programs Again",
        "$(list-filter) Checked in the Background",
        "$(debug-restart) Restart Language Server",
        "$(output) Show Output",
      ],
    );
    assert.deepEqual(items[1].action, { kind: "open", uri: "file:///w/main.jai" });
    assert.deepEqual(
      items[1].buttons?.map((b) => b.action),
      [
        { kind: "reload", uri: "file:///w/main.jai" },
        { kind: "unload", uri: "file:///w/main.jai" },
      ],
    );
    assert.equal(items[2].description, "tools/my%20build.jai · unloaded");
    assert.deepEqual(
      items[2].buttons?.map((b) => b.tooltip),
      ["Load"],
    );
    assert.deepEqual(items[4].action, { kind: "reload" });
    assert.equal(items[5].description, "Programs only");
    assert.deepEqual(items[5].action, { kind: "indexing" });
  });

  it("leaves out the background choice for a server that does not report it", () => {
    assert.ok(!menu(running({ ...status, indexing: undefined }), relative).some((i) => i.action?.kind === "indexing"));
  });

  it("offers a restart and the output while the server is not running", () => {
    assert.deepEqual(
      menu({ kind: "stopped" }, relative).map((i) => i.action?.kind),
      ["restart", "log"],
    );
  });
});

describe("popover", () => {
  it("links every entry and button to its action", () => {
    const text = popover(running(status), relative);
    const lines = text.split("\n\n");

    assert.equal(lines[0], "**jacket · up to date (1 program, 1 unloaded)**");
    assert.ok(text.includes(`[$(file-code) main.jai](command:jai.programAction?${args({ kind: "open", uri: "file:///w/main.jai" })} "main.jai")`));
    assert.ok(text.includes(`[$(close)](command:jai.programAction?${args({ kind: "unload", uri: "file:///w/main.jai" })} "Unload")`));
    assert.ok(text.includes(`[$(refresh) Check All Programs Again](command:jai.programAction?${args({ kind: "reload" })})`));
    assert.ok(text.includes("— Programs only"));
  });

  it("offers a restart and the output when the server is not running", () => {
    const text = popover({ kind: "stopped" }, relative);
    assert.ok(text.startsWith("**jacket · the language server is not running**"));
    assert.ok(text.includes("Restart Language Server") && text.includes("Show Output"));
  });
});
