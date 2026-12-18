// The browser side of stdlib/Extensions/WebSocket (wasm.jai): host functions for engine.mjs that run a
// Jai program's `Ws_Client` on the page's WebSocket.
//
// createWebSocketHost() returns { functions, closeAll }. Merge `functions` into the `functions` of
// the host you give createEngine, next to the WebGPU host's if you use both. Every function is
// synchronous: incoming messages are queued as they arrive and the program polls for them, so the
// program never suspends on the network.
//
//   import { createWebSocketHost } from "./websocket_host.mjs";
//   const sockets = createWebSocketHost();
//   const host = createWebGPUHost({ canvas });
//   const engine = await createEngine(bytes, { host: { ...host, functions: { ...host.functions, ...sockets.functions } } });
//   ... // when the program is done or the page is leaving: sockets.closeAll();
//
// `options.WebSocket` replaces the page's WebSocket class (tests, or a page that wraps it).
//
// Handles are small integers that are never reused, so a stale handle names nothing instead of
// someone else's connection. Messages are delivered as bytes, text as UTF-8, in arrival order.
// Sends made while the connection is still opening are held and sent in order once it opens.

// WebSocket.readyState values, which the program also sees as its state.
const CONNECTING = 0, OPEN = 1, CLOSING = 2, CLOSED = 3;
// What the program sees as the close code when the connection failed before a close frame.
const ABNORMAL_CLOSURE = 1006;

export function createWebSocketHost({ WebSocket: Socket = globalThis.WebSocket } = {}) {
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();
  const connections = new Map(); // handle -> { socket, messages, held, code }
  let next = 0;

  const int32 = value => Number(BigInt.asIntN(32, value));
  // A view of the program's memory; throws a RangeError for bytes outside it.
  function span(memory, pointer, length, what) {
    const start = Number(pointer);
    const size = memory.buffer.byteLength;
    if (!Number.isSafeInteger(start) || start < 0 || length < 0 || start + length > size) {
      throw new RangeError(`${what} at ${start} (+${length} bytes) is outside the module's memory (${size} bytes)`);
    }
    return new Uint8Array(memory.buffer, start, length);
  }

  function open(connection) {
    const { socket } = connection;
    socket.onopen = () => {
      for (const data of connection.held.splice(0)) socket.send(data);
    };
    socket.onmessage = event => {
      const data = event.data;
      if (typeof data === "string") connection.messages.push({ text: true, bytes: encoder.encode(data) });
      else if (data instanceof ArrayBuffer) connection.messages.push({ text: false, bytes: new Uint8Array(data) });
    };
    socket.onclose = event => {
      connection.code = event.code || ABNORMAL_CLOSURE;
      connection.held.length = 0;
    };
  }

  // CLOSED for a handle that names no connection.
  const state = handle => connections.get(handle)?.socket.readyState ?? CLOSED;

  const functions = {
    // jai_websocket_open(url: *u8, length: s32) -> s32: start connecting; the handle, or -1 when
    // the page refuses the URL (a bad scheme or syntax, a blocked port, mixed content).
    jai_websocket_open([url, length], memory) {
      const text = decoder.decode(span(memory, url, int32(length), "jai_websocket_open url"));
      let socket;
      try {
        socket = new Socket(text);
        socket.binaryType = "arraybuffer";
      } catch {
        return -1;
      }
      const handle = next++;
      const connection = { socket, messages: [], held: [], code: 0 };
      connections.set(handle, connection);
      open(connection);
      return handle;
    },
    // jai_websocket_state(handle: s32) -> s32: 0 connecting, 1 open, 2 closing, 3 closed (also
    // for a failed connection and for a handle that names nothing).
    jai_websocket_state: ([handle]) => state(int32(handle)),
    // jai_websocket_send(handle: s32, data: *u8, length: s32) -> s32: send one binary message;
    // 0 when sent or held until the connection opens, 1 when it is closing or closed.
    jai_websocket_send([handle, data, length], memory) {
      const connection = connections.get(int32(handle));
      if (!connection) return 1;
      const message = span(memory, data, int32(length), "jai_websocket_send data").slice();
      switch (connection.socket.readyState) {
        case CONNECTING: connection.held.push(message); return 0;
        case OPEN: connection.socket.send(message); return 0;
        default: return 1;
      }
    },
    // jai_websocket_peek(handle: s32, size: *s64, text: *u32) -> u32: whether a received message is
    // waiting; if so its byte count and whether it arrived as text.
    jai_websocket_peek([handle, size, text], memory) {
      const message = connections.get(int32(handle))?.messages[0];
      if (!message) return 0;
      span(memory, size, 8, "jai_websocket_peek size");
      span(memory, text, 4, "jai_websocket_peek text");
      const out = new DataView(memory.buffer);
      out.setBigInt64(Number(size), BigInt(message.bytes.length), true);
      out.setUint32(Number(text), message.text ? 1 : 0, true);
      return 1;
    },
    // jai_websocket_take(handle: s32, buffer: *u8, capacity: s64) -> s64: copy the oldest received
    // message to `buffer` and drop it; its byte count, or -1 when there is none or it does not fit.
    jai_websocket_take([handle, buffer, capacity], memory) {
      const connection = connections.get(int32(handle));
      const message = connection?.messages[0];
      const room = Number(BigInt.asIntN(64, capacity));
      if (!message || message.bytes.length > room) return -1;
      span(memory, buffer, message.bytes.length, "jai_websocket_take buffer").set(message.bytes);
      connection.messages.shift();
      return message.bytes.length;
    },
    // jai_websocket_close_code(handle: s32) -> s32: the close code once the connection is closed (1006
    // when it failed or was never reached), else 0.
    jai_websocket_close_code([handle]) {
      const connection = connections.get(int32(handle));
      if (!connection) return ABNORMAL_CLOSURE;
      return connection.socket.readyState === CLOSED ? connection.code || ABNORMAL_CLOSURE : 0;
    },
    // jai_websocket_close(handle: s32): start closing a live connection with a normal close; messages
    // already received stay readable. Nothing happens when it is already closing or closed.
    jai_websocket_close([handle]) {
      const connection = connections.get(int32(handle));
      if (!connection) return;
      const { socket } = connection;
      connection.held.length = 0;
      if (socket.readyState === CONNECTING || socket.readyState === OPEN) socket.close(1000);
    },
    // jai_websocket_free(handle: s32): forget the connection and its queued messages. A connection that
    // is somehow still live is closed first, so nothing is left running with no one to read it.
    jai_websocket_free([handle]) {
      const key = int32(handle);
      const connection = connections.get(key);
      if (!connection) return;
      const { socket } = connection;
      if (socket.readyState === CONNECTING || socket.readyState === OPEN) socket.close(1000);
      socket.onopen = socket.onmessage = socket.onclose = null;
      connections.delete(key);
    },
  };

  return {
    functions,
    // Closes every connection the program left open, for when the program ends or the page unloads.
    closeAll() {
      for (const handle of [...connections.keys()]) functions.jai_websocket_free([BigInt(handle)]);
    },
  };
}
