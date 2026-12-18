import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { indexingButtons, type ProgramStatus, type ServerState, formatMemory, memoryDetail, memoryText, menu, statusBar } from "../../src/programs";

const running = (status: ProgramStatus): ServerState => ({ kind: "running", status });
const relative = (uri: string) => uri.replace("file:///w/", "");
const status: ProgramStatus = {
  checking: false,
  programs: [
    { uri: "file:///w/main.jai", unloaded: false },
    { uri: "file:///w/tools/my%20build.jai", unloaded: true },
  ],
  indexing: "programs",
};

describe("status item", () => {
  it("has an icon for the state: spinning while the server starts or checks, a check when idle, a slash when stopped", () => {
    assert.deepEqual(statusBar({ kind: "starting" }), { text: "$(sync~spin) jacket", detail: "starting the language server" });
    assert.equal(statusBar(running({ ...status, checking: true })).text, "$(sync~spin) jacket");
    assert.equal(statusBar(running(status)).text, "$(check) jacket");
    assert.deepEqual(statusBar({ kind: "stopped" }), { text: "$(circle-slash) jacket", detail: "the language server is not running" });
  });

  it("counts the programs, and the unloaded ones apart", () => {
    assert.equal(statusBar(running(status)).detail, "2 programs, 1 unloaded • up to date");
    assert.equal(statusBar(running({ checking: true, programs: [] })).detail, "no programs • checking");
  });

  it("shows the indexing progress in the text and the detail", () => {
    const indexing = { ...status, checking: true, memory: 100 * 2 ** 20, progress: { finished: 5, total: 12, percentage: 42 } };
    const shown = statusBar(running(indexing));

    assert.equal(shown.text, "$(sync~spin) jacket • indexing 42% • 100 MiB");
    assert.equal(shown.detail, "2 programs, 1 unloaded • indexing 42% (5/12) • 100 MiB");
  });

  it("names what the compiler is doing, and shows no number when there is none", () => {
    const indexing = { ...status, checking: true, progress: { finished: 0, total: 2, message: "running #run build() (first.jai:18)" } };
    const shown = statusBar(running(indexing));

    assert.equal(shown.text, "$(sync~spin) jacket • indexing");
    assert.equal(shown.detail, "2 programs, 1 unloaded • indexing: running #run build() (first.jai:18)");
  });
});

describe("memory", () => {
  it("is MiB below a GiB and GiB with one decimal above", () => {
    assert.equal(formatMemory(212 * 2 ** 20), "212 MiB");
    assert.equal(formatMemory(1023.4 * 2 ** 20), "1023 MiB");
    assert.equal(formatMemory(1.5 * 2 ** 30), "1.5 GiB");
    assert.equal(formatMemory(4 * 2 ** 30), "4.0 GiB");
  });

  it("shows what is in RAM in brackets when it differs from what is held by more than about 10%", () => {
    const held = { ...status, memory: 858 * 2 ** 20, memoryResident: 15 * 2 ** 20 };

    assert.equal(statusBar(running(held)).text, "$(check) jacket • 858 MiB (15 MiB active)");
    assert.equal(
      statusBar(running(held)).detail,
      "2 programs, 1 unloaded • up to date • 858 MiB held, 15 MiB in RAM now; the rest is compressed or swapped by the OS",
    );
    assert.equal(memoryText({ ...held, memoryResident: 700 * 2 ** 20 }), "858 MiB (700 MiB active)");
    assert.equal(memoryText({ ...held, memoryResident: 780 * 2 ** 20 }), "858 MiB");
  });

  it("leaves the bracket out when the two are within about 10%", () => {
    const close = { ...status, memory: 200 * 2 ** 20, memoryResident: 185 * 2 ** 20 };

    assert.equal(memoryText(close), "200 MiB");
    assert.equal(statusBar(running(close)).detail, "2 programs, 1 unloaded • up to date • 200 MiB");
    assert.equal(memoryText({ ...close, memoryResident: 210 * 2 ** 20 }), "200 MiB");
    assert.equal(memoryText({ ...status, memory: 200 * 2 ** 20 }), "200 MiB", "an older jailsp sends no resident bytes");
    assert.equal(memoryText(status), undefined);
  });

  it("puts the limit after the held bytes", () => {
    const held = { ...status, memory: 858 * 2 ** 20, memoryResident: 15 * 2 ** 20, memoryLimit: 2 ** 32 };

    assert.equal(memoryDetail(held), "858 MiB of 4.0 GiB held, 15 MiB in RAM now; the rest is compressed or swapped by the OS");
  });

  it("follows the text after a bullet, and the limit is in the detail only", () => {
    const sized = { ...status, memory: 212 * 2 ** 20, memoryLimit: 2 ** 32 };

    assert.equal(statusBar(running(sized)).text, "$(check) jacket • 212 MiB");
    assert.equal(statusBar(running(sized)).detail, "2 programs, 1 unloaded • up to date • 212 MiB of 4.0 GiB");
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
        "$(list-filter) Change Background Checking…",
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

describe("indexing question", () => {
  it("offers the three choices and marks the current one", () => {
    assert.deepEqual(indexingButtons("programs").map((b) => b.label), ["Programs only (current)", "All programs and tests", "Open files only"]);
    assert.deepEqual(indexingButtons(undefined).map((b) => b.indexing), ["programs", "all", "open"]);
  });
});
