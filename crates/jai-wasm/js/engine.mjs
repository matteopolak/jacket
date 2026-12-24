// Host glue for jai_wasm.wasm, shipped in the browser bundle. Browsers, the hosted playground and the Node checks instantiate the exact same Rust compiler (jaic, interpreter backend).
//
// `host` (optional) offers the program procedures the sandbox does not implement:
// `{ functions: { name(args, memory) }, output(text, stream) }`, as webgpu_host.mjs builds them.
// `args` are the call's 64-bit slots as BigInts (pointers are addresses in `memory.buffer`); a
// function returns its result (a number, BigInt or boolean) or a promise of it. A promise
// suspends the module through JSPI, so such programs must run with `playAsync`.
// The engine itself answers `getentropy` from the JavaScript runtime's secure random source
// (`crypto.getRandomValues`); a host function of the same name takes its place.
//
// `assets` (optional) lets Extensions/Assets fetch files: `{ base, limit }`. `load_asset(path)`
// fetches `path` resolved against the `base` URL (a directory), refusing paths that leave it and
// responses over `limit` bytes (16 MiB by default). The request carries the page's own credentials
// (cookies, for hosts such as GitHub Codespaces port forwarding that authenticate every request)
// and follows redirects, but only the files of `base` are handed over: when a redirect ended
// anywhere else, on another origin or outside `base`, the response is dropped.
// `storage` (optional) lets Extensions/Storage keep what a program saves, in IndexedDB:
// `{ space, limit, quota }`. `space` names a set of saves; a program only ever reads and writes the
// space the page gives it, so pages that run other people's code give each its own. It is read at
// every call, so a page that keeps one engine can change it between runs. `limit` bounds one value
// (16 MiB by default) and `quota` the values and names of a whole space (64 MiB).
// `http` (optional) lets the client of Extensions/Http make requests with `fetch`:
// `{ credentials, maxOpen }`. `credentials` is fetch's: "omit" (the default) sends neither cookies
// nor HTTP authentication and no referrer, so pages that run other people's code leave it out;
// "same-origin" and "include" send the page's. The browser's CORS rules apply in every case.
// `maxOpen` bounds the responses a program holds unread (64 by default). It needs JSPI: without it
// the functions are not offered.
// `library` (optional) maps workspace paths (`modules/Shapes/module.jai`) to the text of files the
// programs `lsp` is asked about can import. `play` takes such files with the program's own.
// The engine also answers `jai_host_provides` for every function it and `host` offer.
export async function createEngine(wasmBytes, { host, assets, storage, http, library } = {}) {
  const module = await WebAssembly.compile(wasmBytes);
  const unknown = WebAssembly.Module.imports(module).filter(i => i.module !== "jai_host");
  if (unknown.length !== 0) throw new Error("This runtime build unexpectedly requires host imports.");
  const jspi = typeof WebAssembly.Suspending === "function" && typeof WebAssembly.promising === "function";
  let instance;
  let pending = null;
  let lastError = "";
  // Addresses cross the imports and exports as wasm32 `usize` values, which JavaScript sees as
  // signed i32 numbers (a memory64 build would pass BigInts): `address` makes them the unsigned
  // byte offsets they are, and `view` checks a range against the memory before touching it.
  const address = value => (typeof value === "bigint" ? Number(BigInt.asUintN(64, value)) : value >>> 0);
  function view(Type, at, count, what) {
    const start = address(at);
    const bytes = count * Type.BYTES_PER_ELEMENT;
    const size = instance.exports.memory.buffer.byteLength;
    if (start + bytes > size) throw new RangeError(`${what} at ${start} (+${bytes} bytes) is outside the module's memory (${size} bytes)`);
    return new Type(instance.exports.memory.buffer, start, count);
  }
  const memory = {
    get buffer() { return instance.exports.memory.buffer; },
    alloc: size => address(instance.exports.jai_host_alloc(size)),
    free: (ptr, size) => instance.exports.jai_host_free(ptr, size),
  };
  const utf8 = new TextDecoder();
  function store(results, count, value) {
    if (count === 0 || value === undefined || value === null) return;
    let bits;
    if (typeof value === "bigint") bits = BigInt.asUintN(64, value);
    else if (typeof value === "boolean") bits = value ? 1n : 0n;
    else if (Number.isInteger(value)) bits = BigInt.asUintN(64, BigInt(value));
    else throw new TypeError(`host function returned ${value}`);
    view(BigUint64Array, results, count, "results")[0] = bits;
  }
  function fail(error) { lastError = String(error?.message ?? error); return 2; }
  // `getentropy` fills at most 256 bytes and answers 0, or -1 when it cannot.
  const builtins = {
    getentropy([buffer, length]) {
      const count = address(length);
      if (count > 256) return -1;
      globalThis.crypto.getRandomValues(view(Uint8Array, buffer, count, "entropy buffer"));
      return 0;
    },
  };
  if (assets?.base !== undefined) Object.assign(builtins, assetFunctions(assets, view, address));
  if (storage !== undefined) Object.assign(builtins, storageFunctions(storage, view, address));
  if (http !== undefined && jspi) Object.assign(builtins, httpFunctions(http, view, address));
  const imports = { jai_host: {
    call(name, nameLength, args, count, results, resultCount) {
      const functions = { ...builtins, ...host?.functions };
      functions.jai_host_provides = ([at, length]) => Object.hasOwn(functions, utf8.decode(view(Uint8Array, at, address(length), "name")));
      try {
        const key = utf8.decode(view(Uint8Array, name, address(nameLength), "name"));
        if (!Object.hasOwn(functions, key)) return 1;
        const value = functions[key](Array.from(view(BigUint64Array, args, address(count), "arguments")), memory);
        if (value && typeof value.then === "function") { pending = value; return 3; }
        store(results, address(resultCount), value);
        return 0;
      } catch (error) { return fail(error); }
    },
    wait: jspi
      ? new WebAssembly.Suspending(async (results, resultCount) => {
          const promise = pending;
          pending = null;
          try { store(results, address(resultCount), await promise); return 0; } catch (error) { return fail(error); }
        })
      : () => fail("waiting for the page needs JavaScript Promise Integration (WebAssembly.Suspending)"),
    error(buffer, capacity) {
      const bytes = new TextEncoder().encode(lastError).subarray(0, address(capacity));
      view(Uint8Array, buffer, bytes.length, "error buffer").set(bytes);
      return bytes.length;
    },
    output(data, length, toStderr) {
      host?.output?.(utf8.decode(view(Uint8Array, data, address(length), "output")), toStderr ? "stderr" : "stdout");
    },
    now_ms: () => performance.now(),
    wall_ms: () => Date.now(),
  } };
  instance = await WebAssembly.instantiate(module, imports);
  const api = instance.exports;
  const runAsync = jspi ? WebAssembly.promising(api.jai_play_run) : null;
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();
  const lspExports = ["reset", "input", "add_file", "dispatch", "output_len", "output_ptr", "diagnostic_len", "diagnostic_ptr"];
  const supportsLsp = lspExports.every(name => typeof api[`jai_lsp_${name}`] === "function");
  // A response is decoded where the module left it: one copy, not a call per byte.
  function readLanguage(kind, limit) {
    const length = api[`jai_lsp_${kind}_len`]();
    if (!Number.isInteger(length) || length < 0 || length > limit) throw new Error("Language response byte limit exceeded.");
    if (length === 0) return "";
    return new TextDecoder("utf-8", { fatal: true }).decode(view(Uint8Array, api[`jai_lsp_${kind}_ptr`](), length, "language response"));
  }
  function languageCheck(status) { if (status !== 0) throw new Error(readLanguage("diagnostic", 2 * 1024 * 1024) || "Language boundary rejected the request."); }
  function languagePush(bytes) {
    const at = api.jai_lsp_input(bytes.length);
    if (address(at) === 0) languageCheck(1);
    view(Uint8Array, at, bytes.length, "language input").set(bytes);
  }
  if (supportsLsp) {
    languageCheck(api.jai_lsp_reset());
    // `library` maps workspace paths to the text of files every program can import, for the
    // language server; `play` takes them among its files.
    for (const [path, text] of Object.entries(library ?? {})) {
      languagePush(encoder.encode(`${path}\0${text}`));
      languageCheck(api.jai_lsp_add_file());
    }
  }
  if (!["reset", "input", "finish_file", "run", "output_len", "output_ptr", "error_len", "error_ptr"].every(name => typeof api[`jai_play_${name}`] === "function")) throw new Error("Compiler module is missing the playground bridge.");
  function playRead(kind) {
    const length = api[`jai_play_${kind}_len`]();
    return length === 0 ? "" : decoder.decode(view(Uint8Array, api[`jai_play_${kind}_ptr`](), length, "playground response"));
  }
  function playCheck(status) { if (status !== 0) throw new Error(playRead("error") || "Playground boundary rejected the request."); }
  function panicMessage() {
    try {
      const length = Math.min(api.jai_play_panic_len(), 4096);
      return length === 0 ? "" : decoder.decode(view(Uint8Array, api.jai_play_panic_ptr(), length, "panic message"));
    } catch { return ""; }
  }
  // `data` is text (sent as UTF-8) or bytes.
  function playPush(channel, data) {
    const bytes = typeof data === "string" ? encoder.encode(data) : data;
    const at = api.jai_play_input(channel, bytes.length);
    if (address(at) === 0) playCheck(1);
    if (bytes.length !== 0) view(Uint8Array, at, bytes.length, "input buffer").set(bytes);
  }
  function prepare(files, main, { budget, args, stdin, libraryRoot } = {}) {
      if (typeof main !== "string" || !files || typeof files !== "object") throw new TypeError("play needs a file map and a main path.");
      if (budget !== undefined && (!Number.isSafeInteger(budget) || budget <= 0)) throw new RangeError("budget must be a positive integer.");
      if (typeof api.jai_play_set_budget === "function") playCheck(api.jai_play_set_budget(budget === undefined ? 0 : Math.min(0xffffffff, Math.ceil(budget / 1000))));
      else if (budget !== undefined) throw new Error("This compiler build does not support execution budgets.");
      playCheck(api.jai_play_reset());
      // Errors as blocks with line numbers and context, uncoloured: the page colours them.
      if (typeof api.jai_play_set_diagnostics === "function") playCheck(api.jai_play_set_diagnostics(2, 0));
      for (const [name, contents] of Object.entries(files)) {
        if (typeof contents !== "string" && !(contents instanceof Uint8Array)) throw new TypeError("Every supplied file must be text or a Uint8Array.");
        playPush(0, name); playPush(1, contents); playCheck(api.jai_play_finish_file());
      }
      playPush(2, main);
      if (libraryRoot !== undefined) {
        if (typeof libraryRoot !== "string" || !libraryRoot.length) throw new TypeError("libraryRoot must be a nonempty relative directory.");
        if (typeof api.jai_play_accepts_library_root !== "function" || api.jai_play_accepts_library_root() !== 1) throw new Error("This compiler build does not support a supplied library root.");
        playPush(5, libraryRoot);
      }
      // `args`: the program's argv (name first). `stdin`: its whole input; leave it out and the
      // page's `jai_stdin_read` host function supplies input as the program reads (playAsync).
      if (args !== undefined) for (const arg of args) { if (typeof arg !== "string" || arg.includes("\0")) throw new TypeError("Every argument must be text without NUL."); playPush(3, `${arg}\0`); }
      if (stdin !== undefined) playPush(4, String(stdin));
  }
  function crashed(error) {
    // A call stack that ran out unwinds through the module as a trap does (`InternalError` in Firefox).
    const overflow = (error instanceof RangeError && /call stack/i.test(error.message)) || /too much recursion/i.test(error?.message);
    if (!(error instanceof WebAssembly.RuntimeError) && !overflow) return error;
    const reason = overflow ? "the program recursed too deeply for this browser's call stack" : panicMessage() || error.message;
    const crash = new Error(`The compiler crashed: ${reason}`);
    crash.compilerCrashed = true; // the instance is unusable; callers must create a new engine
    return crash;
  }
  return {
    // `files` maps each workspace path to its contents, as text or a Uint8Array of bytes.
    // Result: { exitCode, stdout, stderr, output: [{ stream: "stdout" | "stderr", text }], rendered, diagnostics }.
    // `budget` bounds the interpreter (interpreter steps, rounded up to thousands); a runaway program then
    // fails with "execution budget exhausted" instead of hanging the worker. `args` is the program's
    // argv and `stdin` its whole input (see `prepare`).
    play(files, main, options = {}) {
      prepare(files, main, options);
      try { playCheck(api.jai_play_run()); } catch (error) { throw crashed(error); }
      return JSON.parse(playRead("output"));
    },
    // Like `play`, for programs that wait for the page (WebGPU, animation frames): resolves when
    // the program ends. Needs JSPI; without it this runs synchronously and such waits fail.
    async playAsync(files, main, options = {}) {
      prepare(files, main, options);
      try { playCheck(runAsync ? await runAsync() : api.jai_play_run()); } catch (error) { throw crashed(error); }
      return JSON.parse(playRead("output"));
    },
    jspi,
    ...(supportsLsp ? { lsp(message) {
      const text = JSON.stringify(message);
      if (typeof text !== "string" || text.length > 1024 * 1024) throw new Error("Language message byte limit exceeded.");
      const bytes = encoder.encode(text); if (bytes.length > 1024 * 1024) throw new Error("Language message byte limit exceeded.");
      languagePush(bytes);
      try { languageCheck(api.jai_lsp_dispatch()); } catch (error) { throw crashed(error); }
      const result = JSON.parse(readLanguage("output", 2 * 1024 * 1024)); if (!Array.isArray(result)) throw new Error("Invalid language response envelope."); return result;
    } } : {})
  };
}

// Extensions/Assets in the browser: `jai_asset_fetch` resolves to a handle (0 when the path is
// refused or the fetch fails), `jai_asset_size` and `jai_asset_take` hand its bytes over once.
export function assetFunctions({ base, limit = 16 * 1024 * 1024 }, view, address) {
  const root = new URL(base, globalThis.location?.href);
  if (!root.pathname.endsWith("/")) root.pathname += "/";
  if (!Number.isSafeInteger(limit) || limit < 0) throw new RangeError("assets.limit must be a byte count.");
  const decoder = new TextDecoder("utf-8", { fatal: true });
  const held = new Map();
  let next = 1;
  // The same rule as stays_inside in stdlib/internal/relative-path/module.jai.
  const relative = path => path.length > 0 && !/[\\:\0]/.test(path) && path.split("/").every(part => part !== "" && part !== "..");
  async function fetchAsset(path) {
    if (!relative(path)) return 0;
    // `#`, `?` and `%` are characters of a file name here, not URL syntax.
    const url = new URL(path.split("/").map(encodeURIComponent).join("/"), root);
    if (url.origin !== root.origin || !url.pathname.startsWith(root.pathname)) return 0;
    try {
      const response = await fetch(url, { credentials: "same-origin", redirect: "follow" });
      if (!response.ok) return 0;
      if (response.redirected) {
        const final = new URL(response.url);
        if (final.origin !== root.origin || !final.pathname.startsWith(root.pathname)) return 0;
      }
      const declared = Number(response.headers.get("content-length") ?? 0);
      if (declared > limit) return 0;
      const bytes = new Uint8Array(await response.arrayBuffer());
      if (bytes.length > limit) return 0;
      held.set(next, bytes);
      return next++;
    } catch { return 0; }
  }
  return {
    jai_asset_fetch([at, length]) {
      let path;
      try { path = decoder.decode(view(Uint8Array, at, address(length), "asset path")); } catch { return 0; }
      return fetchAsset(path);
    },
    jai_asset_size: ([handle]) => held.get(Number(handle))?.length ?? 0,
    jai_asset_take([handle, at, length]) {
      const bytes = held.get(Number(handle));
      if (!bytes || address(length) !== bytes.length) return 0;
      held.delete(Number(handle));
      view(Uint8Array, at, bytes.length, "asset buffer").set(bytes);
      return 1;
    },
  };
}

// The values of `Storage_Error` in stdlib/Extensions/Storage.
const STORAGE = { ok: 0, notFound: 1, badName: 2, full: 3, unavailable: 4, failed: 5 };

// Extensions/Storage in the browser. Saves are kept in the IndexedDB database `jacket-storage`
// under `[space, program, name]`, their sizes in a second store so that a quota check reads no
// value. `jai_storage_load` and `_list` resolve to a handle (or minus the error) whose bytes
// `jai_storage_size` and `jai_storage_take` hand over once.
export function storageFunctions(options, view, address) {
  const { limit = 16 * 1024 * 1024, quota = 64 * 1024 * 1024 } = options;
  for (const [key, value] of [["limit", limit], ["quota", quota]]) {
    if (!Number.isSafeInteger(value) || value < 0) throw new RangeError(`storage.${key} must be a byte count.`);
  }
  const decoder = new TextDecoder("utf-8", { fatal: true });
  const encoder = new TextEncoder();
  const held = new Map();
  let next = 1;
  let database = null;

  const space = () => {
    const value = options.space;
    if (value !== undefined && typeof value !== "string") throw new TypeError("storage.space must be text.");
    return value || null;
  };
  // Null when this context has no IndexedDB or refuses to open it.
  function open() {
    database ??= new Promise(resolve => {
      if (!globalThis.indexedDB) return resolve(null);
      const request = globalThis.indexedDB.open("jacket-storage", 1);
      request.onupgradeneeded = () => {
        request.result.createObjectStore("files");
        request.result.createObjectStore("sizes");
      };
      request.onsuccess = () => {
        request.result.onversionchange = () => { request.result.close(); database = null; };
        resolve(request.result);
      };
      request.onerror = () => { database = null; resolve(null); };
    });
    return database;
  }
  const reply = request => new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
  const committed = transaction => new Promise((resolve, reject) => {
    transaction.oncomplete = () => resolve();
    transaction.onabort = () => reject(transaction.error ?? new DOMException("aborted", "AbortError"));
  });
  // Runs `body(files, sizes)` in one transaction; its result once the transaction is committed, or
  // the error's value. `body` may only await requests of its own transaction.
  async function transact(mode, body, failure) {
    const name = space();
    const db = name === null ? null : await open();
    if (db === null) return failure(STORAGE.unavailable);
    try {
      const transaction = db.transaction(["files", "sizes"], mode, { durability: "strict" });
      const end = committed(transaction);
      end.catch(() => {});
      const result = await body(transaction.objectStore("files"), transaction.objectStore("sizes"), name);
      await end;
      return result;
    } catch (error) {
      return failure(error?.name === "QuotaExceededError" ? STORAGE.full : STORAGE.failed);
    }
  }
  // Every key of the space, or of one program in it: arrays sort after strings.
  const within = (...prefix) => IDBKeyRange.bound(prefix, [...prefix, []]);
  const text = (at, length) => decoder.decode(view(Uint8Array, at, address(length), "storage name"));
  // The program and name a call gives, or null when either is not UTF-8.
  function key(args) {
    try {
      return [text(args[0], args[1]), args.length > 2 ? text(args[2], args[3]) : undefined];
    } catch { return null; }
  }
  function hold(bytes) {
    held.set(next, bytes);
    return next++;
  }
  const compareBytes = (a, b) => {
    const shared = Math.min(a.length, b.length);
    for (let i = 0; i < shared; i++) if (a[i] !== b[i]) return a[i] - b[i];
    return a.length - b.length;
  };

  return {
    jai_storage_save(args) {
      const found = key(args);
      if (found === null) return STORAGE.badName;
      const [program, name] = found;
      // Copied now: the program's memory can move while the database answers.
      const bytes = view(Uint8Array, args[4], address(args[5]), "storage data").slice();
      if (bytes.length > limit) return STORAGE.full;
      return transact("readwrite", async (files, sizes, inSpace) => {
        const [keys, costs] = await Promise.all([reply(sizes.getAllKeys(within(inSpace))), reply(sizes.getAll(within(inSpace)))]);
        let used = 0;
        for (let i = 0; i < keys.length; i++) {
          const [, ownProgram, other] = keys[i];
          if (ownProgram === program && other === name) continue;
          // One save cannot be a folder of another, as on a file system.
          if (ownProgram === program && (other.startsWith(`${name}/`) || name.startsWith(`${other}/`))) return STORAGE.badName;
          used += costs[i];
        }
        const cost = bytes.length + encoder.encode(name).length;
        if (used + cost > quota) return STORAGE.full;
        files.put(bytes, [inSpace, program, name]);
        sizes.put(cost, [inSpace, program, name]);
        return STORAGE.ok;
      }, error => error);
    },
    jai_storage_load(args) {
      const found = key(args);
      if (found === null) return -STORAGE.badName;
      return transact("readonly", async (files, _sizes, inSpace) => {
        const bytes = await reply(files.get([inSpace, ...found]));
        return bytes === undefined ? -STORAGE.notFound : hold(bytes);
      }, error => -error);
    },
    jai_storage_delete(args) {
      const found = key(args);
      if (found === null) return STORAGE.badName;
      return transact("readwrite", async (files, sizes, inSpace) => {
        const full = [inSpace, ...found];
        if (await reply(sizes.getKey(full)) === undefined) return STORAGE.notFound;
        files.delete(full);
        sizes.delete(full);
        return STORAGE.ok;
      }, error => error);
    },
    jai_storage_list(args) {
      const found = key(args);
      if (found === null) return -STORAGE.badName;
      return transact("readonly", async (_files, sizes, inSpace) => {
        const keys = await reply(sizes.getAllKeys(within(inSpace, found[0])));
        const names = keys.map(k => encoder.encode(`${k[2]}\0`)).sort(compareBytes);
        const bytes = new Uint8Array(names.reduce((sum, n) => sum + n.length, 0));
        let at = 0;
        for (const one of names) { bytes.set(one, at); at += one.length; }
        return hold(bytes);
      }, error => -error);
    },
    jai_storage_size: ([handle]) => held.get(Number(handle))?.length ?? 0,
    jai_storage_take([handle, at, length]) {
      const bytes = held.get(Number(handle));
      if (!bytes || address(length) !== bytes.length) return 0;
      held.delete(Number(handle));
      view(Uint8Array, at, bytes.length, "storage buffer").set(bytes);
      return 1;
    },
  };
}

// The values of `Client_Error_Kind` in stdlib/Extensions/Http that the page reports.
const HTTP = { transport: 1, timedOut: 2, invalidUrl: 3, unsupported: 12 };

// The client of Extensions/Http in the browser: one `fetch` per handle, its body handed over as
// the program reads it, so the browser stops receiving while the program does not. A failed call
// returns minus a `Client_Error_Kind` and `jai_http_error` then gives the reason.
export function httpFunctions({ credentials = "omit", maxOpen = 64 }, view, address) {
  if (!["omit", "same-origin", "include"].includes(credentials)) throw new RangeError("http.credentials must be omit, same-origin or include.");
  if (!Number.isSafeInteger(maxOpen) || maxOpen < 1) throw new RangeError("http.maxOpen must be a positive count.");
  const decoder = new TextDecoder("utf-8", { fatal: true });
  const encoder = new TextEncoder();
  const open = new Map();
  let next = 1;
  let lastError = "";
  const fail = (kind, message) => { lastError = message; return -kind; };
  const copy = (at, length) => view(Uint8Array, at, address(length), "request").slice();
  function release(handle) {
    const request = open.get(handle);
    if (!request) return;
    open.delete(handle);
    clearTimeout(request.timer);
    request.controller.abort();
  }
  // Why a fetch or a read of its body failed. A browser does not say whether the network or CORS refused,
  // so the message says what a server has to send.
  function failure(request, error) {
    if (request.timedOut) return fail(HTTP.timedOut, "the request took longer than its timeout");
    return fail(HTTP.transport, "the server could not be reached, or did not allow this page (CORS; the browser's console says which): "
      + "it must send Access-Control-Allow-Origin, and answer a preflight with Access-Control-Allow-Methods and -Headers"
      + ` (${error?.message ?? error})`);
  }
  async function start(method, url, headers, body, timeout, follow) {
    if (open.size >= maxOpen) return fail(HTTP.transport, `${maxOpen} responses are open: close one first`);
    const request = { controller: new AbortController(), timedOut: false, rest: null };
    if (timeout > 0) request.timer = setTimeout(() => { request.timedOut = true; request.controller.abort(); }, Math.min(timeout, 0x7fffffff));
    try {
      const response = await fetch(url, {
        method, headers, body, credentials, redirect: follow ? "follow" : "manual",
        referrerPolicy: credentials === "omit" ? "no-referrer" : undefined, signal: request.controller.signal,
      });
      if (response.type === "opaqueredirect") {
        clearTimeout(request.timer);
        request.controller.abort();
        return fail(HTTP.unsupported, "the server answered with a redirect, which a browser does not let a page read");
      }
      request.response = response;
      request.reader = response.body?.getReader() ?? null;
      const head = [response.statusText];
      for (const [name, value] of response.headers) head.push(name, value);
      request.head = encoder.encode(head.map(part => `${part}\0`).join(""));
      const handle = next++;
      open.set(handle, request);
      return handle;
    } catch (error) {
      clearTimeout(request.timer);
      return failure(request, error);
    }
  }
  async function read(handle, at, capacity) {
    const request = open.get(handle);
    if (!request) return fail(HTTP.transport, "the request is closed");
    try {
      while (!request.rest?.length) {
        const { done, value } = request.reader ? await request.reader.read() : { done: true };
        // A browser ends an aborted body with an error; an empty one that timed out must too.
        if (done && request.timedOut) return failure(request, "aborted");
        if (done) { clearTimeout(request.timer); return 0; }
        request.rest = value;
      }
    } catch (error) { return failure(request, error); }
    const part = request.rest.subarray(0, capacity);
    view(Uint8Array, at, part.length, "response buffer").set(part);
    request.rest = request.rest.subarray(part.length);
    return part.length;
  }
  return {
    jai_http_open([method, methodLength, url, urlLength, headers, headersLength, body, bodyLength, timeout, follow]) {
      let target;
      let verb;
      const fields = [];
      try {
        verb = decoder.decode(copy(method, methodLength));
        target = new URL(decoder.decode(copy(url, urlLength)));
        const parts = decoder.decode(copy(headers, headersLength)).split("\0");
        for (let at = 0; at + 1 < parts.length; at += 2) fields.push([parts[at], parts[at + 1]]);
        new Headers(fields);
      } catch (error) { return fail(HTTP.invalidUrl, `the request cannot be sent: ${error.message}`); }
      if (target.protocol !== "http:" && target.protocol !== "https:") return fail(HTTP.invalidUrl, "only http:// and https:// URLs can be requested");
      const bytes = address(bodyLength) === 0 ? undefined : copy(body, bodyLength);
      return start(verb, target, fields, bytes, Number(BigInt.asIntN(64, timeout)), Number(BigInt.asUintN(32, follow)) !== 0);
    },
    jai_http_status: ([handle]) => open.get(Number(handle))?.response.status ?? 0,
    jai_http_head_size: ([handle]) => open.get(Number(handle))?.head.length ?? 0,
    jai_http_head([handle, at, length]) {
      const head = open.get(Number(handle))?.head;
      if (head && address(length) === head.length) view(Uint8Array, at, head.length, "response head").set(head);
    },
    jai_http_read: ([handle, at, capacity]) => read(Number(handle), at, address(capacity)),
    jai_http_error([at, capacity]) {
      const bytes = encoder.encode(lastError).subarray(0, address(capacity));
      view(Uint8Array, at, bytes.length, "error buffer").set(bytes);
      return bytes.length;
    },
    jai_http_close([handle]) { release(Number(handle)); },
  };
}
