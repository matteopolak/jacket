// @ts-check
// Compiles and runs programs with the browser build of the compiler. It lives in a worker so a
// program that never ends can be stopped by ending the worker, and the page stays responsive.
//
// A request is `{ id, engine, wasm }` plus one of:
//   `program`: the text of one example, run as `main.jai`;
//   `files`, `main`, `play`: a workspace, the file to run and `{ budget, args, stdin }`;
//   `lsp`: one language-server message (or a list of them), answered as `{ id, lsp }` with the
//          messages the server sent back;
//   `warm`: only load the compiler.
// `storage` names the space Extensions/Storage saves in; without it the program has none.
// Extensions/Http requests go out with no cookies, HTTP authentication or referrer, since the page
// runs code its reader did not write.
// `assets` (a URL) is where the program's `load_asset` calls fetch from. `modules` (a URL) is a
// JSON map of the library's files, supplied beside every program and to the language server, so a
// program can import them.
// The reply is `{ id, result, ms }`, `{ id, ready }` for a warm-up, or `{ id, error, crashed }`.
// Requests are answered one at a time: a program that waits for the page (a fetch, a save) leaves
// the compiler suspended, and it cannot be entered again until the program ends.

/**
 * The browser build of the compiler, which is loaded from a URL the page names.
 * @typedef {{ playAsync: (files: Record<string, string>, main: string, options: { budget: number, args?: string[], stdin?: string }) => Promise<unknown> }} Engine
 */

/** @type {Engine | null} */
let engine = null;
/** The library files last fetched, by URL. @type {{ url: string, files: Record<string, string> } | null} */
let library = null;
/** What the loaded engine was made for, so a request for other assets or modules gets its own. */
let loaded = '';
/** The storage the engine saves in, whose space each run sets. */
const storage = { space: '' };
/** The end of the request being answered. */
let turn = Promise.resolve();

const scope = /** @type {DedicatedWorkerGlobalScope} */ (/** @type {unknown} */ (self));

scope.addEventListener('message', (event) => {
  turn = turn.then(() => answer(/** @type {MessageEvent} */ (event).data));
});

/** @param {any} request */
async function answer(request) {
  const { id, engine: engineUrl, wasm, assets, modules } = request;
  storage.space = request.storage || '';
  try {
    if (modules && library?.url !== modules) {
      const response = await fetch(modules);
      if (!response.ok) throw new Error('The library modules could not be loaded.');
      library = { url: modules, files: await response.json() };
    }
    const supplied = modules ? library?.files : {};
    const key = [engineUrl, assets || '', modules || ''].join('\n');
    if (!engine || loaded !== key) {
      const module = await import(engineUrl);
      const bytes = new Uint8Array(await (await fetch(wasm)).arrayBuffer());
      engine = /** @type {Engine} */ (
        await module.createEngine(bytes, {
          storage,
          http: {},
          library: supplied,
          ...(assets ? { assets: { base: assets } } : {}),
        })
      );
      loaded = key;
    }
    if (request.warm) {
      scope.postMessage({ id, ready: true });
      return;
    }
    if (request.lsp !== undefined) {
      const server = /** @type {{ lsp?: (message: unknown) => unknown[] }} */ (engine);
      if (!server.lsp) throw new Error('This compiler build has no language server.');
      /** @type {unknown[]} */
      const messages = [].concat(request.lsp);
      scope.postMessage({
        id,
        lsp: messages.flatMap((m) => /** @type {unknown[]} */ (server.lsp?.(m))),
      });
      return;
    }
    const running = engine;
    const started = performance.now();
    // The budget counts interpreter steps, so a loop that never ends stops with a message.
    const files = {
      ...supplied,
      ...(request.files || { 'main.jai': request.program }),
    };
    const play = { budget: 200_000_000, ...request.play };
    const result = await running.playAsync(files, request.main || 'main.jai', play);
    scope.postMessage({ id, result, ms: performance.now() - started });
  } catch (error) {
    const failure = /** @type {{ compilerCrashed?: boolean, message?: string } | null} */ (error);
    const crashed = Boolean(failure && failure.compilerCrashed);
    if (crashed) engine = null;
    scope.postMessage({ id, error: String((failure && failure.message) || error), crashed });
  }
}
