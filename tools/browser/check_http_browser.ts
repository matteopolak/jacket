#!/usr/bin/env node
// The client of Extensions/Http in a real browser: runs tests/compiler/language/browser-io/http.jai
// in a worker of headless Chrome, on the interpreter engine and as compiled wasm, against a server
// on an origin of its own, so the browser's CORS rules apply.
//
//   node tools/browser/check_http_browser.ts --engine target/ci-wasm --jaic target/debug/jaic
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

const source = path.join(root, 'tests/compiler/language/browser-io/http.jai');
const scratch = await mkdtemp(path.join(tmpdir(), 'jacket-http-'));
const compiled = path.join(scratch, 'http.wasm');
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
  '/http.jai': source,
  '/http.wasm': compiled,
  ...(engine ? { '/jai_wasm.wasm': path.join(engine, 'jai_wasm.wasm') } : {}),
};
const WORKER = `
import { createEngine } from './engine.mjs';
import { instantiateProgram } from './aot_host.mjs';

self.onmessage = async ({ data: { kind, args, options } }) => {
  try {
    if (kind === 'interp') {
      const bytes = await (await fetch('jai_wasm.wasm')).arrayBuffer();
      const engine = await createEngine(bytes, options);
      const text = await (await fetch('http.jai')).text();
      const r = await engine.playAsync({ 'main.jai': text }, 'main.jai', { args: ['main', ...args] });
      if (r.exitCode !== 0 || r.diagnostics.length) throw new Error(r.rendered || r.stderr || 'exit ' + r.exitCode);
      self.postMessage({ stdout: r.stdout });
    } else {
      let stdout = '';
      const bytes = await (await fetch('http.wasm')).arrayBuffer();
      const program = await instantiateProgram(bytes, { ...options, args: ['main', ...args], output: (t) => (stdout += t) });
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
document.cookie = 'secret=1; SameSite=Lax';
window.run = (request) => new Promise((resolve, reject) => {
  const worker = new Worker('worker.mjs', { type: 'module' });
  worker.onmessage = ({ data }) => { worker.terminate(); data.error ? reject(new Error(data.error)) : resolve(data.stdout); };
  worker.onerror = (e) => { worker.terminate(); reject(new Error(e.message || 'the worker failed to start')); };
  worker.postMessage(request);
});
</script>`;

const refusedHeader = (name: string) =>
  `${name} UNSUPPORTED (a browser does not let a page set the \`${name}\` header)`;

/** The byte at `index` of /big is `index % 251`. */
const BIG = Buffer.from(Array.from({ length: 1 << 20 }, (_, index) => index % 251));

async function echo(request: http.IncomingMessage) {
  let body = '';
  for await (const chunk of request) body += chunk;
  return JSON.stringify({
    method: request.method,
    body,
    content_type: request.headers['content-type'] ?? '',
    token: request.headers['x-token'] ?? '',
    cookie: request.headers.cookie ?? '',
  });
}

/** The server the programs call, which allows any origin except at /nocors. */
const api: http.RequestListener = async (request, response) => {
  const url = request.url ?? '/';
  const cors = { 'access-control-allow-origin': '*' };
  const send = (status: number, type: string, body: string) =>
    void response.writeHead(status, { ...cors, 'content-type': type }).end(body);
  if (request.method === 'OPTIONS' && request.headers['access-control-request-method'])
    return void response
      .writeHead(204, {
        ...cors,
        'access-control-allow-methods': 'GET, POST, PUT, PATCH, DELETE, HEAD, OPTIONS',
        'access-control-allow-headers': '*',
      })
      .end();
  if (url === '/echo') return send(200, 'application/json', await echo(request));
  if (url === '/note') return send(200, 'application/json', '{"name":"n","size":7}');
  if (url === '/text') return send(200, 'text/plain', 'not json');
  if (url === '/status')
    return send(404, 'application/problem+json', '{"title":"Gone","detail":"no such note"}');
  if (url === '/nocors') return void response.writeHead(200).end('hidden');
  if (url === '/redirect')
    return void response.writeHead(302, { ...cors, location: '/text' }).end();
  if (url === '/big') {
    response.writeHead(200, { ...cors, 'content-type': 'application/octet-stream' });
    for (let at = 0; at < BIG.length; at += 65_536) response.write(BIG.subarray(at, at + 65_536));
    return void response.end();
  }
  if (url === '/slow') return; // never answers
  if (url === '/slowbody') {
    response.writeHead(200, { ...cors, 'content-type': 'text/plain' });
    return void response.write('the start');
  }
  send(404, 'text/plain', '');
};

const serve: http.RequestListener = async (request, response) => {
  const url = request.url ?? '/';
  if (url === '/') return void response.writeHead(200, { 'content-type': 'text/html' }).end(PAGE);
  if (url === '/worker.mjs')
    return void response.writeHead(200, { 'content-type': 'text/javascript' }).end(WORKER);
  if (url === '/echo')
    return void response
      .writeHead(200, { 'content-type': 'application/json' })
      .end(await echo(request));
  const file = files[url];
  if (!file) return void response.writeHead(404).end();
  const type = url.endsWith('.mjs') ? 'text/javascript' : 'application/octet-stream';
  response.writeHead(200, { 'content-type': type }).end(await readFile(file));
};
const servers: http.Server[] = [];
/** A server on a port of its own, so an origin of its own. */
async function listen(listener: http.RequestListener) {
  const server = http.createServer(listener);
  servers.push(server);
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  return `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
}
const origin = await listen(serve);
const other = await listen(api);

const profile = path.join(scratch, 'profile');
const child = spawn(
  chrome,
  ['--headless=new', '--no-sandbox', '--remote-debugging-port=0', `--user-data-dir=${profile}`],
  { stdio: ['ignore', 'ignore', 'pipe'] },
);

try {
  const port = await waitForDevToolsPort(child, profile);
  const version = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json();
  const browser = await new Connection(version.webSocketDebuggerUrl).open();
  const { targetId } = await browser.cdp<{ targetId: string }>('Target.createTarget', {
    url: origin,
  });
  const page = await new Connection(`ws://127.0.0.1:${port}/devtools/page/${targetId}`).open();
  for (;;) {
    if (await page.evaluate<boolean>('typeof window.run === "function"')) break;
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
  const go = (kind: string, name: string, base: string, options: object = { http: {} }) =>
    page.evaluate<string>(`window.run(${JSON.stringify({ kind, args: [name, base], options })})`);

  const json = 'application/json';
  const methods = [
    'get 200 GET [] [] NONE [t1]',
    `post 200 POST [{"name":"a","size":2}] [${json}] NONE [t1]`,
    `put 200 PUT [{"name":"b","size":3}] [${json}] NONE [t1]`,
    `patch 200 PATCH [{"name":"c","size":4}] [${json}] NONE [t1]`,
    'delete 200 DELETE [] [] NONE [t1]',
    'send 200 POST [raw] [text/plain] NONE [t1]',
    'head NONE 200',
    `header true ${json}`,
    'options NONE 200',
    '',
  ].join('\n');
  const errors = [
    'json NONE n 7',
    'status STATUS 404 Gone no such note',
    'decode DECODE 200',
    'response NONE 404',
    'url INVALID_URL',
    'closed port TRANSPORT',
    'cors TRANSPORT',
    'cors says what to send true',
    'moved NONE not json',
    '',
  ].join('\n');
  const pieces = [
    `pieces NONE ${BIG.length} true 0`,
    `whole NONE ${BIG.length}`,
    'twice BODY',
    'too large TOO_LARGE',
    '',
  ].join('\n');
  const timeouts = ['slow head TIMED_OUT', 'slow body NONE 200 TIMED_OUT', 'after NONE n', ''].join(
    '\n',
  );
  const forbidden = [
    'Cookie',
    'host',
    'Sec-Fetch-Mode',
    'Proxy-Authorization',
    'User-Agent',
    'Content-Length',
  ];
  const refused = [
    ...forbidden.map(refusedHeader),
    'get body UNSUPPORTED (a browser cannot send a body with GET or HEAD)',
    'limit UNSUPPORTED (a browser follows up to 20 redirects by itself: `max_redirects` can only be 0 or left as it is)',
    'no redirects UNSUPPORTED (the server answered with a redirect, which a browser does not let a page read)',
    'http2 UNSUPPORTED (a browser chooses the HTTP version: `http2` cannot be turned off)',
    'user agent UNSUPPORTED (a browser sends its own User-Agent: `user_agent` cannot be set)',
    'upgrade UNSUPPORTED (a web page cannot upgrade a connection)',
    '',
  ].join('\n');

  for (const kind of [...(engine ? ['interp'] : []), ...(jaic ? ['compiled'] : [])]) {
    for (const [name, expected] of Object.entries({ methods, errors, pieces, timeouts, refused }))
      assert.equal(await go(kind, name, other), expected, `${kind}: ${name}`);
    assert.equal(await go(kind, 'cookies', origin), 'cookie NONE []\n', `${kind}: no credentials`);
    assert.equal(
      await go(kind, 'cookies', origin, { http: { credentials: 'same-origin' } }),
      'cookie NONE [secret=1]\n',
      `${kind}: the page's credentials when it asks`,
    );
    assert.match(
      await go(kind, 'errors', other, {}),
      /^json UNSUPPORTED/,
      `${kind}: a page that does not offer HTTP`,
    );
    console.log(`PASS: http (${kind})`);
  }
  page.close();
  browser.close();
} finally {
  const exited = new Promise((resolve) => child.once('exit', resolve));
  child.kill();
  await exited;
  for (const server of servers) {
    server.closeAllConnections();
    server.close();
  }
  await rm(scratch, { recursive: true, force: true });
}
