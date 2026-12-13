// Times what VS Code makes of the language server: opens a generated workspace in VS Code with the
// extension, types in a body and measures edit to result for hints, diagnostics, hover, completion,
// signature help and semantic tokens. Not part of `test:e2e`.
//
//   JAILSP=/path/to/release/jailsp [VSCODE_EXECUTABLE=...] pnpm run test:latency [25000x6 150000x36]
//
// The program is the one tools/bench/lsp_editor.py works in, so the table is comparable with that
// script on the same machine. JACKET_LATENCY_KEYS and JACKET_LATENCY_ROUNDS set the sample counts
// (20 and 6).
import { runTests } from "@vscode/test-electron";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import * as path from "node:path";
import { table } from "./report";

async function measure(spec: string, jailsp: string, root: string): Promise<void> {
  const scratch = mkdtempSync(path.join(tmpdir(), "jai-lat-"));
  const layout = execFileSync("python3", [path.join(root, "tools", "bench", "lsp_workspace.py"), spec, path.join(scratch, "program")], {
    env: { ...process.env, PYTHONPATH: path.join(root, "tools") },
    encoding: "utf8",
    maxBuffer: 1 << 24,
  });
  const workspace = (JSON.parse(layout) as { workspace: string }).workspace;
  mkdirSync(path.join(workspace, ".vscode"), { recursive: true });
  writeFileSync(
    path.join(workspace, ".vscode", "settings.json"),
    JSON.stringify({
      "jacket.server.path": path.resolve(jailsp),
      "jacket.toolchain.autoDownload": "never",
      "jacket.indexing": "all",
      "editor.inlayHints.enabled": "on",
      ...(process.env.JACKET_LATENCY_TRACE ? { "jacket.trace.server": "messages" } : {}),
    }),
  );
  const out = path.join(scratch, "times.json");
  const userData = mkdtempSync(path.join(tmpdir(), "jai-vsc-"));
  await runTests({
    extensionDevelopmentPath: path.resolve(__dirname, "..", "..", ".."),
    extensionTestsPath: path.join(__dirname, "suite.cjs"),
    vscodeExecutablePath: process.env.VSCODE_EXECUTABLE || undefined,
    extensionTestsEnv: { JACKET_LATENCY_LAYOUT: layout, JACKET_LATENCY_OUT: out, JACKET_NO_UPDATE_CHECK: "1" },
    launchArgs: [workspace, "--user-data-dir", userData, "--disable-extensions", "--skip-welcome", "--skip-release-notes", "--disable-workspace-trust", "--disable-gpu"],
  });
  console.log(`### ${spec} in VS Code\n\n${table(JSON.parse(readFileSync(out, "utf8")))}\n`);
  if (process.env.JACKET_LATENCY_TRACE) console.log(`logs: ${userData}`);
  rmSync(scratch, { recursive: true, force: true });
}

async function main(): Promise<void> {
  const jailsp = process.env.JAILSP;
  if (!jailsp) throw new Error("set JAILSP to a release jailsp (cargo build --release -p jai-language-server)");
  const root = path.resolve(__dirname, "..", "..", "..", "..", "..");
  process.env.JAIC_STDLIB ??= path.join(root, "stdlib");
  const given = process.argv.slice(2);
  for (const spec of given.length ? given : ["25000x6", "150000x36"]) {
    await measure(spec, jailsp, root);
  }
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
