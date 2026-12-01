// Runs example programs in the browser compiler (`jacket doc --runtime`), the way the Run button's
// worker does: the same engine, a `main.jai`, the same step budget.
//
//   node run_examples.mjs <runtime dir> <programs.json> <shard> <shards> <modules.json>
//
// `modules.json` maps `modules/<path>` to the text of the library's files, supplied beside
// `main.jai` so a program can import them.
//
// `programs.json` is an array of `{ text, timeoutSeconds, lsp }`; `timeoutSeconds` is a decimal
// string, so a budget larger than a double holds still reads exactly. Prints one JSON line per
// program of this shard: `{ i, ok, message, output, marks, hints, roles, hovers }`, where `output`
// is what a program that ran printed and the rest what the language server says about its text
// (`factsOf` in editor-lsp.mjs, which sits beside this script), for a program with `lsp` set (one
// a page edits). A library other than the standard library has none, because the server would
// not see its modules.
//
// The compiler runs synchronously, so each shard compiles in a worker thread: the main thread can
// stop a program that outlives its timeout, and the shard goes on with a fresh worker.
import { readFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { Worker, isMainThread, parentPort, workerData } from "node:worker_threads";
import { createServer, factsOf } from "./editor-lsp.mjs";

/** The longest delay `setTimeout` takes. */
const LONGEST_DELAY = 2_147_483_647;

/** The worker: one engine, kept for every program that does not crash it. */
async function compile() {
  const { runtime, modules } = workerData;
  const { createEngine } = await import(pathToFileURL(resolve(runtime, "engine.mjs")).href);
  const bytes = await readFile(join(runtime, "jai_wasm.wasm"));
  let engine = null;
  let server = null;
  const known = new Map();
  const library = Object.keys(modules).length > 0;
  parentPort.on("message", async ({ text, lsp: asked }) => {
    let line;
    try {
      engine ??= await createEngine(bytes);
      const r = engine.play({ ...modules, "main.jai": text }, "main.jai", { budget: 200_000_000 });
      const printed = (r.stdout || "") + (r.stderr || "");
      const errors = (r.diagnostics || []).some(d => d.severity === "error");
      if (r.exitCode === 0 && !errors) {
        line = { ok: true, message: "", output: printed };
      } else {
        const why = r.rendered || printed ||
          (r.exitCode !== null ? `The example exited with status ${r.exitCode}.` : "The example did not compile.");
        line = { ok: false, message: why.trim() };
      }
      // The page's editors ask the same server the same way when a reader starts one.
      if (asked && !library && engine.lsp) {
        const lsp = engine;
        server ??= createServer(async messages => messages.flatMap(m => lsp.lsp(m)));
        try {
          // The server answers only for text that changed.
          if (!known.has(text)) known.set(text, await factsOf(server, text));
          Object.assign(line, known.get(text));
        } catch {
          // No marks for this program; the page shows the editor without them.
          server = null;
        }
      }
    } catch (error) {
      if (error && error.compilerCrashed) {
        engine = null;
        server = null;
      }
      line = { ok: false, message: String((error && error.message) || error) };
    }
    parentPort.postMessage(line);
  });
}

/** What `worker` answers for `program`, or the reason it was stopped; `retire` when the worker is no use after. */
function run(worker, program) {
  const seconds = program.timeoutSeconds ?? "60";
  if (!/^(0|[1-9]\d*)$/u.test(seconds)) throw new Error(`invalid example timeout ${seconds}`);
  return new Promise(done => {
    const finish = (line, retire) => {
      clearTimeout(timer);
      worker.off("message", onMessage);
      worker.off("exit", onExit);
      done({ line, retire });
    };
    const onMessage = line => finish(line, false);
    const onExit = code =>
      finish({ ok: false, message: `The compiler stopped without a result (status ${code}).` }, true);
    const delay = Math.min(Number(seconds) * 1000, LONGEST_DELAY);
    const timer = setTimeout(
      () => finish({ ok: false, message: `Stopped after ${seconds}s.` }, true),
      delay,
    );
    worker.once("message", onMessage);
    worker.once("exit", onExit);
    worker.postMessage({ text: program.text, lsp: program.lsp === true });
  });
}

async function main() {
  const [runtime, file, shard, shards, moduleFile] = process.argv.slice(2);
  const programs = JSON.parse(await readFile(file, "utf8"));
  const modules = JSON.parse(await readFile(moduleFile, "utf8"));
  let worker = null;
  try {
    for (let i = Number(shard); i < programs.length; i += Number(shards)) {
      worker ??= new Worker(new URL(import.meta.url), { workerData: { runtime: resolve(runtime), modules } });
      const { line, retire } = await run(worker, programs[i]);
      if (retire) {
        await worker.terminate();
        worker = null;
      }
      process.stdout.write(JSON.stringify({ i, ...line }) + "\n");
    }
  } finally {
    if (worker) await worker.terminate();
  }
}

if (isMainThread) await main();
else await compile();
