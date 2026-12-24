// Runs a game compiled ahead of time (`jaic -os wasm`, a WebAssembly module) on a page. The module's
// imports are the same host procedures the playground's interpreter answers, so this adapts the
// hosts that exist already (webgpu_host.mjs, audio_host.mjs, websocket_host.mjs, the assets of
// engine.mjs) to a real module's imports, and gives it WASI (wasi_host.mjs).
//
//   const host = createWebGPUHost({ canvas, output });
//   Object.assign(host.functions, createAudioHost().functions);
//   const program = await instantiateProgram(bytes, { host, assets: { base: "assets/" }, output });
//   const { exitCode } = await program.run();
//
// A host function takes the call's arguments as 64-bit BigInt slots and the program's memory
// (`{ buffer, alloc, free }`), like the interpreter's. Floats arrive as their bits. The program is run
// through JavaScript Promise Integration, so the calls that wait for the page (the next frame, a fetch,
// a sleep) suspend it without blocking the page; a browser without it cannot run the program.
import { assetFunctions, httpFunctions, storageFunctions } from "./engine.mjs";
import { createWasi, ProgramExit } from "./wasi_host.mjs";
import { pointerSize, readImports } from "./wasm_imports.mjs";

const WASI = "wasi_snapshot_preview1";
// Host functions that wait for the page, whatever host provides them.
const SUSPENDING = [
  "jai_webgpu_wait", "jai_asset_fetch",
  "jai_storage_save", "jai_storage_load", "jai_storage_delete", "jai_storage_list",
  "jai_http_open", "jai_http_read",
];

const utf8 = new TextDecoder();
const scratch = new DataView(new ArrayBuffer(8));

// A call's argument as the host's 64-bit slot.
function slot(type, value) {
  switch (type) {
    case "i32": return BigInt(value >>> 0);
    case "i64": return BigInt.asUintN(64, value);
    case "f32": scratch.setFloat32(0, value, true); return BigInt(scratch.getUint32(0, true));
    case "f64": scratch.setFloat64(0, value, true); return scratch.getBigUint64(0, true);
  }
  throw new TypeError(`a host call cannot take a ${type}`);
}

// A host function's result as the value its import returns.
function result(type, value) {
  if (type === undefined) return undefined;
  if (typeof value === "boolean") value = value ? 1 : 0;
  switch (type) {
    case "i32": return Number(BigInt.asIntN(32, BigInt(value ?? 0)));
    case "i64": return BigInt.asIntN(64, BigInt(value ?? 0));
    case "f32": case "f64": return Number(value ?? 0);
  }
  throw new TypeError(`a host call cannot return a ${type}`);
}

// Instantiates `wasm` (the module's bytes) with the page's hosts. Options:
//   host:   { functions, suspending?, futures?, output? } as createWebGPUHost returns, with the audio and
//           WebSocket functions merged into `functions`. `futures` names the functions that return a
//           WGPUFuture (the interpreter writes it through a last argument).
//   assets: { base, limit } for Extensions/Assets, as engine.mjs takes it.
//   storage: { space, limit, quota } for Extensions/Storage, as engine.mjs takes it.
//   http: { credentials, maxOpen } for the client of Extensions/Http, as engine.mjs takes it.
//   args, env: the program's argv and environment. output(text, stream): its standard output and error.
// Returns { exports, run() }; run() resolves { exitCode } when the program returns or calls exit.
export async function instantiateProgram(wasm, { host = {}, assets, storage, http, args = ["game"], env = {}, output = () => {} } = {}) {
  const bytes = wasm instanceof Uint8Array ? wasm : new Uint8Array(wasm);
  const module = await WebAssembly.compile(bytes);
  if (typeof WebAssembly.Suspending !== "function" || typeof WebAssembly.promising !== "function") {
    throw new Error("this browser lacks WebAssembly JSPI, which the program needs to wait for the page");
  }
  let instance = null;
  // `pointerSize` is 4 for a wasm32 program and 8 for a wasm64 one: hosts that read the program's structs need it.
  const memory = {
    pointerSize: pointerSize(bytes),
    get buffer() { return instance.exports.memory.buffer; },
    alloc: size => Number(instance.exports.jai_host_alloc(BigInt(size))),
    free: (pointer) => instance.exports.jai_host_free(BigInt(pointer)),
  };
  const view = (Type, at, count) => new Type(memory.buffer, Number(BigInt.asUintN(64, BigInt(at))), count);
  const address = value => Number(BigInt.asUintN(64, BigInt(value)));
  const functions = {
    getentropy([buffer, length]) {
      if (length > 256n) return -1;
      globalThis.crypto.getRandomValues(view(Uint8Array, buffer, Number(length)));
      return 0;
    },
    jai_sched_yield_for_wait: () => 0, // a program has one thread here
    ...(assets?.base !== undefined ? assetFunctions(assets, view, address) : {}),
    ...(storage !== undefined ? storageFunctions(storage, view, address) : {}),
    ...(http !== undefined ? httpFunctions(http, view, address) : {}),
    ...host.functions,
  };
  functions.jai_host_provides = ([at, length]) => Object.hasOwn(functions, utf8.decode(view(Uint8Array, at, Number(length))));
  const suspending = new Set([...SUSPENDING, ...(host.suspending ?? [])]);
  const futures = new Set(host.futures ?? []);
  const wasi = createWasi({ args, env, output });
  let futureOut = 0;

  // One import of the module: a function of its real signature that calls the host's slot-based one.
  function hostImport({ name, params, results }) {
    const call = functions[name];
    if (!call) return () => { throw new Error(`the page provides no host function ${name}`); };
    const returnsFuture = futures.has(name);
    const invoke = args => {
      const slots = args.map((value, i) => slot(params[i], value));
      if (returnsFuture) {
        futureOut ||= memory.alloc(8);
        slots.push(BigInt(futureOut));
      }
      const value = call(slots, memory);
      return returnsFuture ? { done: () => view(BigUint64Array, futureOut, 1)[0] } : value;
    };
    const finish = value => (returnsFuture ? value.done() : result(results[0], value));
    if (suspending.has(name)) return new WebAssembly.Suspending(async (...args) => finish(await invoke(args)));
    return (...args) => {
      const value = invoke(args);
      if (!returnsFuture && value && typeof value.then === "function") {
        throw new Error(`host function ${name} waits for the page but is not declared as suspending`);
      }
      return finish(value);
    };
  }
  const wasiImport = ({ name }) => {
    const call = wasi.imports[name];
    if (!call) return () => 52; // ENOSYS
    return wasi.suspending.has(name) ? new WebAssembly.Suspending(call) : call;
  };

  const imports = {};
  for (const item of readImports(bytes)) {
    if (item.kind !== "function") throw new Error(`the program imports a ${item.kind} (${item.module}.${item.name}), which this page cannot provide`);
    (imports[item.module] ??= {})[item.name] = item.module === WASI ? wasiImport(item) : hostImport(item);
  }
  instance = await WebAssembly.instantiate(module, imports);
  wasi.setMemory(instance.exports.memory);

  return {
    exports: instance.exports,
    async run() {
      const start = WebAssembly.promising(instance.exports._start);
      try {
        await start();
        return { exitCode: 0 };
      } catch (error) {
        if (error instanceof ProgramExit) return { exitCode: error.code };
        throw error;
      } finally {
        wasi.finish();
      }
    },
  };
}
