// Extensions/Assets in the browser: assetFunctions in crates/jai-wasm/js/engine.mjs fetches a program's
// files under the page's `assets.base`. Run against a local HTTP server and the runtime's own fetch.
//
//   node --test tools/bindings/test_assets.ts
import assert from 'node:assert/strict';
import http from 'node:http';
import type { AddressInfo } from 'node:net';
import test from 'node:test';
import { assetFunctions } from '../../crates/jai-wasm/js/engine.mjs';

type Handler = (request: http.IncomingMessage, response: http.ServerResponse) => void;

/** Serves `handler` on a free local port; `origin` is its address. */
async function serve(handler: Handler) {
  const server = http.createServer(handler);
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  const origin = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
  return { origin, close: () => new Promise((resolve) => server.close(resolve)) };
}

/** The asset functions over a fake program memory holding `path` at offset 16. */
function setup(base: string, limit?: number) {
  const memory = new Uint8Array(1 << 16);
  const view = (_type: unknown, at: number | bigint, count: number) =>
    new Uint8Array(memory.buffer, Number(at), count);
  const assets = assetFunctions({ base, limit }, view, (v: number | bigint) => Number(v));
  const fetchPath = (path: string) => {
    const bytes = new TextEncoder().encode(path);
    memory.set(bytes, 16);
    return assets.jai_asset_fetch([16n, BigInt(bytes.length)]);
  };
  const take = (handle: number | bigint) => {
    const size = Number(assets.jai_asset_size([BigInt(handle)]));
    assert.equal(assets.jai_asset_take([BigInt(handle), 1024n, BigInt(size)]), 1);
    return new TextDecoder().decode(memory.slice(1024, 1024 + size));
  };
  return { fetchPath, take };
}

test('a file under base is fetched with the page credentials and redirects followed', async () => {
  const seen: RequestInit[] = [];
  const real = globalThis.fetch;
  globalThis.fetch = ((url: string | URL, init: RequestInit) => {
    seen.push(init);
    return real(url, init);
  }) as typeof fetch;
  const site = await serve((request, response) => {
    if (request.url === '/game/a.txt') response.end('alpha');
    else response.writeHead(404).end();
  });
  try {
    const { fetchPath, take } = setup(`${site.origin}/game/`);
    assert.equal(take(await fetchPath('a.txt')), 'alpha');
    assert.equal(seen[0]?.credentials, 'same-origin', 'cookies go to the page origin');
    assert.equal(seen[0]?.redirect, 'follow');
    assert.equal(await fetchPath('missing.txt'), 0);
  } finally {
    globalThis.fetch = real;
    await site.close();
  }
});

test('a redirect that stays under base succeeds; one that leaves it is refused', async () => {
  const site = await serve((request, response) => {
    const to = (location: string) => response.writeHead(302, { location }).end();
    switch (request.url) {
      case '/game/login.txt':
        return to('/game/sub/real.txt');
      case '/game/sub/real.txt':
        return void response.end('inside');
      case '/game/out.txt':
        return to('/secret/key.txt');
      case '/game/up.txt':
        return to('/game/../secret/key.txt');
      case '/secret/key.txt':
        return void response.end('secret');
      default:
        return void response.writeHead(404).end();
    }
  });
  try {
    const { fetchPath, take } = setup(`${site.origin}/game/`);
    assert.equal(take(await fetchPath('login.txt')), 'inside');
    assert.equal(await fetchPath('out.txt'), 0, 'outside base');
    assert.equal(await fetchPath('up.txt'), 0, 'out through ..');
  } finally {
    await site.close();
  }
});

test('a redirect to another origin is refused', async () => {
  const other = await serve((_request, response) => {
    response.setHeader('access-control-allow-origin', '*');
    response.end('foreign');
  });
  const site = await serve((_request, response) => {
    response.writeHead(302, { location: `${other.origin}/game/a.txt` }).end();
  });
  try {
    const { fetchPath } = setup(`${site.origin}/game/`);
    assert.equal(await fetchPath('a.txt'), 0);
  } finally {
    await site.close();
    await other.close();
  }
});

test('paths that leave base, and files over the limit, are refused', async () => {
  const site = await serve((_request, response) => void response.end('0123456789'));
  try {
    const { fetchPath } = setup(`${site.origin}/game/`, 8);
    for (const path of ['../a.txt', '/a.txt', 'a/../b.txt', 'C:/a.txt', 'a\\b', '']) {
      assert.equal(await fetchPath(path), 0, path);
    }
    assert.equal(await fetchPath('big.txt'), 0, 'over the limit');
    const roomy = setup(`${site.origin}/game/`);
    assert.equal(roomy.take(await roomy.fetchPath('big.txt')), '0123456789');
  } finally {
    await site.close();
  }
});

test('a file name with URL punctuation names that file', async () => {
  const site = await serve(
    (request, response) => void response.end(decodeURIComponent(request.url!)),
  );
  try {
    const { fetchPath, take } = setup(`${site.origin}/game/`);
    for (const path of ['level #1.txt', 'really?.txt', '100%.txt', '%2e%2e/a.txt', 'a b/c&d.txt']) {
      assert.equal(take(await fetchPath(path)), `/game/${path}`, path);
    }
  } finally {
    await site.close();
  }
});
