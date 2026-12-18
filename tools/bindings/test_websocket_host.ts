// WebSocket in the browser: crates/jai-wasm/js/websocket_host.mjs answers the host calls of
// stdlib/Extensions/WebSocket/wasm.jai with the page's WebSocket. The host functions are tested on
// their own against a fake WebSocket; with a built browser bundle (JAI_WASM_DIR) and JSPI, a Jai
// program also runs in the real engine against a real WebSocket echo server on localhost.
//
//   node --test tools/bindings/test_websocket_host.ts
//   JAI_WASM_DIR=target/ci-wasm node --experimental-wasm-jspi tools/bindings/test_websocket_host.ts
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import http from 'node:http';
import type { AddressInfo } from 'node:net';
import type { Duplex } from 'node:stream';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { createEngine } from '../../crates/jai-wasm/js/engine.mjs';
import { createWebSocketHost } from '../../crates/jai-wasm/js/websocket_host.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');

type Call = (args: bigint[], memory: { buffer: ArrayBuffer }) => number | bigint | undefined;
type Functions = Record<string, Call>;

class FakeSocket {
  static last: FakeSocket;
  static refuse = false;
  binaryType = 'blob';
  readyState = 0;
  sent: Uint8Array[] = [];
  closedWith: number | undefined;
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: unknown }) => void) | null = null;
  onclose: ((event: { code: number }) => void) | null = null;
  url: string;
  constructor(url: string) {
    this.url = url;
    if (FakeSocket.refuse) throw new SyntaxError('refused');
    FakeSocket.last = this;
  }
  send(data: Uint8Array) {
    this.sent.push(data);
  }
  close(code: number) {
    this.closedWith = code;
    this.readyState = 2;
  }
  open() {
    this.readyState = 1;
    this.onopen?.();
  }
  receive(data: unknown) {
    this.onmessage?.({ data });
  }
  finish(code: number) {
    this.readyState = 3;
    this.onclose?.({ code });
  }
}

/** Program memory with `text` at address 16 and room for results after it. */
function memoryWith(text = '') {
  const buffer = new ArrayBuffer(4096);
  new Uint8Array(buffer).set(new TextEncoder().encode(text), 16);
  return { buffer };
}

function newHost() {
  const host = createWebSocketHost({ WebSocket: FakeSocket as never });
  return { host, f: host.functions as unknown as Functions };
}

test('connecting asks the page for an arraybuffer socket, and a refused URL gives -1', () => {
  const { f } = newHost();
  const memory = memoryWith('wss://example.com/x');
  assert.equal(f.jai_websocket_open([16n, 19n], memory), 0);
  assert.equal(FakeSocket.last.url, 'wss://example.com/x');
  assert.equal(FakeSocket.last.binaryType, 'arraybuffer');
  assert.equal(f.jai_websocket_state([0n], memory), 0);

  FakeSocket.refuse = true;
  assert.equal(f.jai_websocket_open([16n, 19n], memory), -1);
  FakeSocket.refuse = false;
  assert.equal(f.jai_websocket_state([77n], memory), 3, 'a handle that names nothing is closed');
});

test('sends made while connecting are held, then sent in order once open', () => {
  const { f } = newHost();
  const memory = memoryWith('ab');
  f.jai_websocket_open([16n, 2n], memory);
  const socket = FakeSocket.last;
  assert.equal(f.jai_websocket_send([0n, 16n, 1n], memory), 0);
  assert.equal(f.jai_websocket_send([0n, 17n, 1n], memory), 0);
  assert.equal(socket.sent.length, 0);
  socket.open();
  assert.deepEqual(
    socket.sent.map((m) => String.fromCharCode(...m)),
    ['a', 'b'],
  );
  assert.equal(f.jai_websocket_send([0n, 16n, 2n], memory), 0);
  assert.equal(socket.sent.length, 3);
  assert.notEqual(
    socket.sent[2].buffer,
    memory.buffer,
    'the page gets a copy, not a view of program memory',
  );
  socket.finish(1006);
  assert.equal(f.jai_websocket_send([0n, 16n, 2n], memory), 1, 'a closed socket takes nothing');
});

test('messages queue in order, text arrives as UTF-8, and take never overflows the buffer', () => {
  const { f } = newHost();
  const memory = memoryWith('x');
  f.jai_websocket_open([16n, 1n], memory);
  const socket = FakeSocket.last;
  socket.open();
  assert.equal(f.jai_websocket_peek([0n, 100n, 108n], memory), 0, 'nothing yet');
  socket.receive(new Uint8Array([1, 2, 3]).buffer);
  socket.receive('é');

  const view = new DataView(memory.buffer);
  assert.equal(f.jai_websocket_peek([0n, 100n, 108n], memory), 1);
  assert.deepEqual([view.getBigInt64(100, true), view.getUint32(108, true)], [3n, 0]);
  assert.equal(
    f.jai_websocket_take([0n, 200n, 2n], memory),
    -1,
    'too small: the message stays queued',
  );
  assert.equal(f.jai_websocket_take([0n, 200n, 3n], memory), 3);
  assert.deepEqual([...new Uint8Array(memory.buffer, 200, 3)], [1, 2, 3]);

  assert.equal(f.jai_websocket_peek([0n, 100n, 108n], memory), 1);
  assert.deepEqual([view.getBigInt64(100, true), view.getUint32(108, true)], [2n, 1]);
  assert.equal(f.jai_websocket_take([0n, 200n, 8n], memory), 2);
  assert.deepEqual([...new Uint8Array(memory.buffer, 200, 2)], [0xc3, 0xa9]);
  assert.equal(f.jai_websocket_take([0n, 200n, 8n], memory), -1);
  socket.receive(new ArrayBuffer(1));
  assert.throws(() => f.jai_websocket_peek([0n, 5000n, 108n], memory), RangeError);
});

test('close shuts the socket down, messages stay readable, free forgets it', () => {
  const { host, f } = newHost();
  const memory = memoryWith('x');
  f.jai_websocket_open([16n, 1n], memory);
  const socket = FakeSocket.last;
  socket.open();
  socket.receive(new ArrayBuffer(1));
  assert.equal(f.jai_websocket_close_code([0n], memory), 0, 'not closed yet');
  f.jai_websocket_close([0n], memory);
  assert.equal(socket.closedWith, 1000);
  assert.equal(f.jai_websocket_state([0n], memory), 2);
  socket.finish(1000);
  assert.equal(f.jai_websocket_close_code([0n], memory), 1000);
  assert.equal(
    f.jai_websocket_peek([0n, 100n, 108n], memory),
    1,
    'a received message outlives the close',
  );

  f.jai_websocket_free([0n], memory);
  assert.equal(f.jai_websocket_state([0n], memory), 3);
  assert.equal(f.jai_websocket_peek([0n, 100n, 108n], memory), 0);
  f.jai_websocket_free([0n], memory); // repeating is harmless

  f.jai_websocket_open([16n, 1n], memory);
  assert.equal(f.jai_websocket_state([1n], memory), 0, 'handles are not reused');
  host.closeAll();
  assert.equal(FakeSocket.last.closedWith, 1000, 'closeAll closes what the program left open');
});

/** One unmasked server frame of `opcode` carrying `payload`. */
function frame(opcode: number, payload: Buffer) {
  const n = payload.length;
  const head =
    n < 126
      ? Buffer.from([0x80 | opcode, n])
      : n < 65536
        ? Buffer.from([0x80 | opcode, 126, n >> 8, n & 255])
        : Buffer.concat([
            Buffer.from([0x80 | opcode, 127]),
            (() => {
              const b = Buffer.alloc(8);
              b.writeBigUInt64BE(BigInt(n));
              return b;
            })(),
          ]);
  return Buffer.concat([head, payload]);
}

/** A server close frame with the status `code`. */
const closeFrame = (code: number) => frame(8, Buffer.from([code >> 8, code & 255]));

/** Answers one client frame: echoes it, or acts on the commands `bye` and `text:`. */
function onFrame(socket: Duplex, opcode: number, payload: Buffer) {
  if (opcode === 8) {
    socket.end(frame(8, payload));
    return;
  } // answer the client's close with its own code
  if (opcode === 9) {
    socket.write(frame(10, payload));
    return;
  }
  const text = payload.toString('utf8');
  if (text === 'bye') {
    // a reply, then the server closes with a code of its own
    socket.write(Buffer.concat([frame(2, Buffer.from('bye-reply')), closeFrame(4001)]));
  } else if (text.startsWith('text:')) {
    socket.write(frame(1, Buffer.from(text.slice(5))));
  } else {
    socket.write(frame(2, payload));
  }
}

/** A WebSocket server on localhost that echoes binary messages; see the commands in `onMessage`. */
function echoServer() {
  const GUID = '258EAFA5-E914-47DA-95CA-C5AB0DC85B11';
  const server = http.createServer((_, response) => {
    response.writeHead(426).end();
  });
  const sockets = new Set<Duplex>();

  server.on('upgrade', (request, socket: Duplex) => {
    sockets.add(socket);
    socket.on('close', () => sockets.delete(socket));
    socket.on('error', () => {});
    const accept = createHash('sha1')
      .update(request.headers['sec-websocket-key'] + GUID)
      .digest('base64');
    socket.write(
      `HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`,
    );

    let pending: Buffer = Buffer.alloc(0);
    socket.on('data', (chunk: Buffer) => {
      pending = Buffer.concat([pending, chunk]);
      for (;;) {
        if (pending.length < 2) return;
        const opcode = pending[0] & 15;
        let length = pending[1] & 127;
        let at = 2;
        if (length === 126) {
          if (pending.length < 4) return;
          length = pending.readUInt16BE(2);
          at = 4;
        } else if (length === 127) {
          if (pending.length < 10) return;
          length = Number(pending.readBigUInt64BE(2));
          at = 10;
        }
        assert(pending[1] & 128, 'a client frame is masked');
        if (pending.length < at + 4 + length) return;
        const mask = pending.subarray(at, at + 4);
        const payload = Buffer.from(pending.subarray(at + 4, at + 4 + length));
        for (let i = 0; i < length; i++) payload[i] ^= mask[i & 3];
        pending = pending.subarray(at + 4 + length);
        onFrame(socket, opcode, payload);
      }
    });
  });

  return {
    server,
    async listen() {
      await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
      return (server.address() as AddressInfo).port;
    },
    async close() {
      for (const socket of sockets) socket.destroy();
      await new Promise((resolve) => server.close(resolve));
    },
  };
}

const bundle = process.env.JAI_WASM_DIR;
const jspi = typeof (WebAssembly as { Suspending?: unknown }).Suspending === 'function';
const skip = !bundle
  ? 'JAI_WASM_DIR is not set'
  : !jspi
    ? 'no JSPI (node --experimental-wasm-jspi)'
    : false;

/**
 * The program, with Extensions/WebSocket imported from the working tree as a workspace directory:
 * the bundle's compiled-in stdlib wins over a workspace file of the same name, and may predate the
 * browser client. Its own imports (Basic, Deflate) come from the bundle's stdlib.
 */
async function workspace(program: string) {
  const files: Record<string, string> = { 'main.jai': program };
  for (const name of ['module.jai', 'handshake.jai', 'wasm.jai']) {
    files[`WebSocket_src/${name}`] = await readFile(
      path.join(ROOT, 'stdlib/Extensions/WebSocket', name),
      'utf8',
    );
  }
  return files;
}

// The program waits for the page with `jai_test_yield` (a promise: the engine suspends it, so the
// page's socket events run); a real program waits in its frame loop.
const PROGRAM = String.raw`
#import "Basic";
#import,dir "WebSocket_src";

jai_test_yield :: () #foreign;

wait_for :: (client: *Ws_Client, state: Ws_Client_State) {
    for 1..5000 {
        if ws_client_state(client) == state return;
        jai_test_yield();
    }
    print("timed out waiting for %\n", state);
    assert(false);
}

next_event :: (client: *Ws_Client) -> Ws_Event {
    for 1..5000 {
        event := ws_client_receive(client);
        if event.kind != .NEED_MORE return event;
        jai_test_yield();
    }
    print("timed out waiting for a message\n");
    assert(false);
    return .{};
}

main :: () {
    print("available %\n", ws_client_available());

    client, error := ws_client_connect("__URL__");
    assert(error.kind == .NONE);
    print("state %\n", ws_client_state(*client));

    // Held until the connection opens, then sent in order.
    assert(ws_client_send(*client, cast([] u8) "early").kind == .NONE);
    wait_for(*client, .OPEN);
    assert(ws_client_send(*client, cast([] u8) "second").kind == .NONE);
    for 1..2 {
        event := next_event(*client);
        print("% % %\n", event.kind, event.opcode, cast(string) event.data);
    }
    print("idle %\n", ws_client_receive(*client).kind);

    // Frames with a 64-bit length, byte for byte.
    big: [..] u8;
    for 0..69999 array_add(*big, cast,no_check(u8) ((it * 7) % 251));
    assert(ws_client_send(*client, big).kind == .NONE);
    event := next_event(*client);
    same := event.kind == .MESSAGE && event.data.count == big.count;
    if same for 0..big.count - 1 { if event.data[it] != big[it] { same = false; break; } }
    print("big % %\n", event.data.count, same);

    assert(ws_client_send(*client, cast([] u8) "text:héllo").kind == .NONE);
    event = next_event(*client);
    print("% % %\n", event.kind, event.opcode, cast(string) event.data);

    assert(ws_client_send(*client, .[]).kind == .NONE);
    event = next_event(*client);
    print("% % %\n", event.kind, event.opcode, event.data.count);

    // A reply and then the server's own close: the reply is still read before the close.
    assert(ws_client_send(*client, cast([] u8) "bye").kind == .NONE);
    event = next_event(*client);
    print("% % %\n", event.kind, event.opcode, cast(string) event.data);
    event = next_event(*client);
    print("% %\n", event.kind, event.code);
    wait_for(*client, .CLOSED);
    print("send after close %\n", ws_client_send(*client, cast([] u8) "late").kind);
    print("again %\n", ws_client_receive(*client).code);
    free(*client);

    // Our own close.
    client, error = ws_client_connect("__URL__");
    assert(error.kind == .NONE);
    wait_for(*client, .OPEN);
    ws_client_close(*client);
    wait_for(*client, .CLOSED);
    print("closed by us %\n", ws_client_receive(*client).code);
    ws_client_close(*client);
    free(*client);

    // Nothing listens there.
    client, error = ws_client_connect("ws://127.0.0.1:__DEAD__/");
    assert(error.kind == .NONE);
    wait_for(*client, .CLOSED);
    print("refused %\n", ws_client_receive(*client).code);
    free(*client);

    client, error = ws_client_connect("http://example.com/");
    print("scheme %\n", error.kind);
}
`;

test('a program talks to a real echo server through the engine', { skip }, async () => {
  assert(bundle);
  const bytes = await readFile(path.join(bundle, 'jai_wasm.wasm'));
  const echo = echoServer();
  const port = await echo.listen();
  const sockets = createWebSocketHost();
  try {
    // A port that was free a moment ago and has no listener.
    const probe = http.createServer();
    await new Promise<void>((resolve) => probe.listen(0, '127.0.0.1', resolve));
    const dead = (probe.address() as AddressInfo).port;
    await new Promise((resolve) => probe.close(resolve));

    const functions = {
      ...sockets.functions,
      jai_test_yield: () => new Promise<void>((resolve) => setTimeout(resolve, 1)),
    };
    const engine = await createEngine(bytes, { host: { functions } as never });
    const program = PROGRAM.replaceAll('__URL__', `ws://127.0.0.1:${port}/echo`).replace(
      '__DEAD__',
      String(dead),
    );
    const result = await engine.playAsync(await workspace(program), 'main.jai', {
      budget: 2_000_000_000,
    });
    assert.equal(result.exitCode, 0, result.stderr + JSON.stringify(result.diagnostics ?? []));
    assert.equal(
      result.stdout,
      [
        'available true',
        'state CONNECTING',
        'MESSAGE BINARY early',
        'MESSAGE BINARY second',
        'idle NEED_MORE',
        'big 70000 true',
        'MESSAGE TEXT héllo',
        'MESSAGE BINARY 0',
        'MESSAGE BINARY bye-reply',
        'CLOSE 4001',
        'send after close CLOSED',
        'again 4001',
        'closed by us 1000',
        'refused 1006',
        'scheme HANDSHAKE',
        '',
      ].join('\n'),
    );
  } finally {
    sockets.closeAll();
    await echo.close();
  }
});

test('a page without the WebSocket host makes connecting fail cleanly', { skip }, async () => {
  assert(bundle);
  const bytes = await readFile(path.join(bundle, 'jai_wasm.wasm'));
  const engine = await createEngine(bytes, {});
  const program = `
#import "Basic";
#import,dir "WebSocket_src";

main :: () {
    print("available %\\n", ws_client_available());
    client, error := ws_client_connect("ws://localhost:1/");
    print("% %\\n", error.kind, error.message);
    print("% %\\n", ws_client_state(*client), ws_client_receive(*client).code);
    free(*client);
}
`;
  const result = await engine.playAsync(await workspace(program), 'main.jai', {
    budget: 100_000_000,
  });
  assert.equal(result.exitCode, 0, result.stderr + JSON.stringify(result.diagnostics ?? []));
  assert.equal(
    result.stdout,
    'available false\nTRANSPORT this page provides no WebSocket\nCLOSED 1006\n',
  );
});
