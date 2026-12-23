#!/usr/bin/env node
// Extensions/Storage in a real browser: runs tests/compiler/language/browser-io/storage.jai in a
// worker of headless Chrome, on the interpreter engine and as compiled wasm, and checks that saves
// survive a reload, that spaces and program names are separate, and each way a call can fail.
//
//   node tools/browser/check_storage_browser.ts --engine target/ci-wasm --jaic target/debug/jaic
//
// `--engine` is a folder with `jai_wasm.wasm` (tools/browser/build_scripting_wasm.py); `--jaic` is a
// compiler with LLVM and wasm-ld, which builds the program for `wasm32-unknown-web`. Give either or
// both. CHROME_PATH overrides the browser.
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import http from 'node:http';
import type { AddressInfo } from 'node:net';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { Connection } from '../dev/cdp.ts';
import { waitForDevToolsPort } from '../dev/chrome_startup.ts';

const root = fileURLToPath(new URL('../../', import.meta.url));
const option = (name: string) => {
  const at = process.argv.indexOf(name);
  return at >= 0 ? path.resolve(process.argv[at + 1] ?? '') : undefined;
};
const engine = option('--engine');
const jaic = option('--jaic');
assert(engine || jaic, 'give --engine DIR, --jaic PATH or both');

const chrome =
  process.env.CHROME_PATH ||
  ['/opt/pw-browsers/chromium'].find((file) => existsSync(file)) ||
  ['google-chrome', 'google-chrome-stable', 'chromium', 'chromium-browser'].find(
    (name) => spawnSync(name, ['--version']).status === 0,
  );
assert(chrome, 'Install Chrome or set CHROME_PATH');

const source = path.join(root, 'tests/compiler/language/browser-io/storage.jai');
const scratch = await mkdtemp(path.join(tmpdir(), 'jacket-storage-'));
const compiled = path.join(scratch, 'storage.wasm');
if (jaic) {
  const build = spawnSync(jaic, [source, '-target', 'wasm32-unknown-web', '-exe', compiled], {
    encoding: 'utf8',
  });
  assert.equal(build.status, 0, build.stderr);
}

// What the page serves: its worker, the hosts, the engine, the compiled program and its source.
const js = path.join(root, 'crates/jai-wasm/js');
const files: Record<string, string> = {
  '/engine.mjs': path.join(js, 'engine.mjs'),
  '/aot_host.mjs': path.join(js, 'aot_host.mjs'),
  '/wasi_host.mjs': path.join(js, 'wasi_host.mjs'),
  '/wasm_imports.mjs': path.join(js, 'wasm_imports.mjs'),
  '/storage.jai': source,
  '/storage.wasm': compiled,
  ...(engine ? { '/jai_wasm.wasm': path.join(engine, 'jai_wasm.wasm') } : {}),
};
const WORKER = `
import { createEngine } from './engine.mjs';
import { instantiateProgram } from './aot_host.mjs';

self.onmessage = async ({ data: { kind, argument, storage, withoutDatabase } }) => {
  try {
    if (withoutDatabase) Object.defineProperty(self, 'indexedDB', { value: undefined });
    const options = storage ? { storage } : {};
    if (kind === 'interp') {
      const bytes = await (await fetch('jai_wasm.wasm')).arrayBuffer();
      const engine = await createEngine(bytes, options);
      const text = await (await fetch('storage.jai')).text();
      const r = await engine.playAsync({ 'main.jai': text }, 'main.jai', { args: ['main', argument] });
      if (r.exitCode !== 0 || r.diagnostics.length) throw new Error(r.rendered || 'exit ' + r.exitCode);
      self.postMessage({ stdout: r.stdout });
    } else {
      let stdout = '';
      const bytes = await (await fetch('storage.wasm')).arrayBuffer();
      const program = await instantiateProgram(bytes, { ...options, args: ['main', argument], output: (t) => (stdout += t) });
      const { exitCode } = await program.run();
      if (exitCode !== 0) throw new Error('exit ' + exitCode + ': ' + stdout);
      self.postMessage({ stdout });
    }
  } catch (error) {
    self.postMessage({ error: String(error?.stack ?? error) });
  }
};
`;
const PAGE = `<!doctype html><meta charset="utf-8"><script type="module">
window.run = (request) => new Promise((resolve, reject) => {
  const worker = new Worker('worker.mjs', { type: 'module' });
  worker.onmessage = ({ data }) => { worker.terminate(); data.error ? reject(new Error(data.error)) : resolve(data.stdout); };
  worker.onerror = (e) => { worker.terminate(); reject(new Error(e.message || 'the worker failed to start')); };
  worker.postMessage(request);
});
</script>`;
const serve: http.RequestListener = async (request, response) => {
  const url = request.url ?? '/';
  if (url === '/') return void response.writeHead(200, { 'content-type': 'text/html' }).end(PAGE);
  if (url === '/worker.mjs')
    return void response.writeHead(200, { 'content-type': 'text/javascript' }).end(WORKER);
  const file = files[url];
  if (!file) return void response.writeHead(404).end();
  const type = url.endsWith('.mjs') ? 'text/javascript' : 'application/octet-stream';
  response.writeHead(200, { 'content-type': type }).end(await readFile(file));
};
const servers: http.Server[] = [];
/** A server on a port of its own, so an origin of its own. */
async function listen() {
  const server = http.createServer(serve);
  servers.push(server);
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  return `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
}
const origin = await listen();

const profile = path.join(scratch, 'profile');
const child = spawn(
  chrome,
  ['--headless=new', '--no-sandbox', '--remote-debugging-port=0', `--user-data-dir=${profile}`],
  { stdio: ['ignore', 'ignore', 'pipe'] },
);

type Request = {
  kind: string;
  argument: string;
  storage?: Record<string, unknown>;
  withoutDatabase?: boolean;
};

try {
  const port = await waitForDevToolsPort(child, profile);
  const version = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json();
  const browser = await new Connection(version.webSocketDebuggerUrl).open();
  const { targetId } = await browser.cdp<{ targetId: string }>('Target.createTarget', {
    url: origin,
  });
  const page = await new Connection(`ws://127.0.0.1:${port}/devtools/page/${targetId}`).open();
  await page.cdp('Page.enable');
  const loaded = async () => {
    for (;;) {
      if (await page.evaluate<boolean>('typeof window.run === "function"')) return;
      await new Promise((resolve) => setTimeout(resolve, 20));
    }
  };
  const run = (request: Request) => page.evaluate<string>(`window.run(${JSON.stringify(request)})`);
  const open = async (url: string) => {
    await page.cdp('Page.navigate', { url });
    await page.evaluate('new Promise((resolve) => setTimeout(resolve, 100))');
    await loaded();
  };
  const reload = async () => {
    await page.cdp('Page.reload', { ignoreCache: true });
    await page.evaluate('new Promise((resolve) => setTimeout(resolve, 100))');
    await loaded();
  };
  await loaded();

  const written = [
    'save NONE',
    'save NONE',
    'under a save BAD_NAME',
    'over a folder BAD_NAME',
    'bad BAD_NAME',
    'list NONE 2 a saves/slot',
    'slot NONE 5 true',
    'other program NOT_FOUND',
    '',
  ].join('\n');
  const kept = 'list NONE 2 a saves/slot\nslot NONE 5 true\nother program NOT_FOUND\n';
  const empty = 'list NONE 0\nslot NOT_FOUND 0 false\nother program NOT_FOUND\n';
  const unavailable = 'list UNAVAILABLE 0\nslot UNAVAILABLE 0 false\nother program UNAVAILABLE\n';

  for (const kind of [...(engine ? ['interp'] : []), ...(jaic ? ['compiled'] : [])]) {
    const space = (name: string, more = {}) => ({ space: `${kind}/${name}`, ...more });
    const go = (argument: string, storage?: Record<string, unknown>, withoutDatabase = false) =>
      run({ kind, argument, storage, withoutDatabase });

    assert.equal(await go('write', space('one')), written, `${kind}: write`);
    await reload();
    assert.equal(await go('read', space('one')), kept, `${kind}: saves survive a reload`);
    assert.equal(await go('read', space('two')), empty, `${kind}: spaces are separate`);
    assert.equal(
      await go('delete', space('one')),
      `delete NONE NONE NOT_FOUND\n${empty}`,
      `${kind}: delete`,
    );
    assert.equal(
      await go('fill', space('quota', { quota: 100 })),
      'big FULL\nsmall NONE\nlist NONE 1\n',
      `${kind}: the space's quota`,
    );
    assert.equal(
      await go('fill', space('limit', { limit: 100 })),
      'big FULL\nsmall NONE\nlist NONE 1\n',
      `${kind}: one value's limit`,
    );
    assert.equal(await go('read'), unavailable, `${kind}: a page without storage`);
    assert.equal(await go('read', { quota: 100 }), unavailable, `${kind}: no space named`);
    assert.equal(await go('read', space('one'), true), unavailable, `${kind}: no IndexedDB`);
    // The browser's own quota: Chrome refuses the write with QuotaExceededError. Chrome remembers
    // what an origin that already wrote may use, so this one has written nothing.
    const fresh = await listen();
    await page.cdp('Storage.overrideQuotaForOrigin', { origin: fresh, quotaSize: 1 });
    await open(fresh);
    assert.match(await go('fill', space('browser')), /^big FULL\n/, `${kind}: the browser's quota`);
    await open(origin);
    console.log(`PASS: storage (${kind})`);
  }
  page.close();
  browser.close();
} finally {
  const exited = new Promise((resolve) => child.once('exit', resolve));
  child.kill();
  await exited;
  for (const server of servers) server.close();
  await rm(scratch, { recursive: true, force: true });
}
