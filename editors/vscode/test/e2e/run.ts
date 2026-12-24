// Launches VS Code with the extension and runs test/e2e/suite in its extension host.
//
//   JAILSP=/path/to/jailsp JAIFMT=/path/to/jaifmt JAIC=/path/to/jaic JACKET=/path/to/jacket
//     [VSCODE_EXECUTABLE=...] npm run test:e2e
//
// Debugging a jacket project also needs `lldb-dap` (LLDB 20 or newer) on the machine.
//
// Use the real formatter: the selection tests check statement formatting as well as applying
// edits. VS Code is downloaded into .vscode-test/ unless VSCODE_EXECUTABLE names an installed one.
import { runTests } from "@vscode/test-electron";
import { cpSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import * as path from "node:path";

// Passes stdout and stderr through and remembers whether `text` was ever written to either.
function watchOutputFor(text: string): { seen(): boolean } {
  let found = false;
  for (const stream of [process.stdout, process.stderr]) {
    const write = stream.write.bind(stream) as (chunk: unknown, ...rest: unknown[]) => boolean;
    stream.write = ((chunk: unknown, ...rest: unknown[]) => {
      if (String(chunk).includes(text)) found = true;
      return write(chunk, ...rest);
    }) as typeof stream.write;
  }
  return { seen: () => found };
}

// Prints the extension's and the language server's log files from `userData` (the server's own
// messages and stderr are in them), so a test that fails only on a CI machine says why.
function printServerLogs(userData: string): void {
  const logs = path.join(userData, "logs");
  const files: string[] = [];
  const walk = (directory: string): void => {
    for (const entry of readdirSync(directory, { withFileTypes: true })) {
      const full = path.join(directory, entry.name);
      if (entry.isDirectory()) walk(full);
      else if (/jacket/i.test(entry.name) && entry.name.endsWith(".log")) files.push(full);
    }
  };
  try {
    walk(logs);
  } catch {
    console.error(`no logs under ${logs}`);
    return;
  }
  for (const file of files) {
    console.error(`===== ${path.relative(logs, file)} =====`);
    console.error(readFileSync(file, "utf8").slice(-20_000));
  }
}

async function main(): Promise<void> {
  const root = path.resolve(__dirname, "..", "..", "..");
  const jailsp = process.env.JAILSP;
  if (!jailsp) throw new Error("set JAILSP to a jailsp executable (cargo build -p jai-language-server)");
  const jaifmt = process.env.JAIFMT;
  if (!jaifmt) throw new Error("set JAIFMT to a jaifmt executable built from this checkout (jaic jaifmt/main.jai -exe target/jaifmt)");

  const jaic = process.env.JAIC;
  if (!jaic) throw new Error("set JAIC to a jaic executable built from this checkout (cargo build -p jaic-cli); the compile-time debugging tests run it");

  const jacket = process.env.JACKET;
  if (!jacket) throw new Error("set JACKET to a jacket executable built from this checkout (cargo build -p jacket); the project debugging test runs it");

  const workspace = mkdtempSync(path.join(tmpdir(), "jai-e2e-"));
  cpSync(path.join(root, "test", "e2e", "fixture"), workspace, { recursive: true });
  mkdirSync(path.join(workspace, ".vscode"), { recursive: true });
  writeFileSync(
    path.join(workspace, ".vscode", "settings.json"),
    JSON.stringify(
      {
        "jacket.server.path": path.resolve(jailsp),
        "jacket.formatter.path": path.resolve(jaifmt),
        "jacket.compiler.path": path.resolve(jaic),
        "jacket.jacket.path": path.resolve(jacket),
        "jacket.toolchain.autoDownload": "never",
        "jacket.trace.server": "messages",
      },
      null,
      2,
    ),
  );

  // The compile-time debugging tests start these by name; `followWith` runs the second after the first.
  const program = path.join(workspace, "compile_time.jai");
  writeFileSync(
    path.join(workspace, ".vscode", "launch.json"),
    JSON.stringify(
      {
        version: "0.2.0",
        configurations: [
          { type: "jai-compile-time", request: "launch", name: "Compile time, then the next", file: program, followWith: "The next one" },
          { type: "jai-compile-time", request: "launch", name: "The next one", file: program },
        ],
      },
      null,
      2,
    ),
  );

  const userData = mkdtempSync(path.join(tmpdir(), "jai-vsc-"));
  const options = {
    extensionDevelopmentPath: root,
    extensionTestsPath: path.join(__dirname, "suite", "index.cjs"),
    vscodeExecutablePath: process.env.VSCODE_EXECUTABLE || undefined,
    // A short user data folder: its IPC socket path must fit in 103 bytes on macOS. No GPU: under
    // xvfb the window's software GL once stalled startup long enough to be killed as unresponsive.
    launchArgs: [workspace, "--user-data-dir", userData, "--disable-extensions", "--skip-welcome", "--skip-release-notes", "--disable-workspace-trust", "--disable-gpu"],
  };

  // A window that stalls during startup is killed by VS Code before any test runs, which says
  // nothing about the extension: launch once more for that, and only that.
  const unresponsive = watchOutputFor("detected unresponsive");
  try {
    await runTests(options);
  } catch (error) {
    if (!unresponsive.seen()) {
      printServerLogs(userData);
      throw error;
    }
    console.error("VS Code reported an unresponsive window during startup; launching it once more");
    await runTests(options);
  }
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
