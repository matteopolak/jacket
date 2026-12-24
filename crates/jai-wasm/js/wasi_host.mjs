// WASI preview 1 for a program compiled with `jaic -os wasm` that runs on a page: the calls
// Wasi_Runtime (stdlib/internal/wasi-runtime) makes, backed by the page. The program has no file
// system here (it loads files with Extensions/Assets, over fetch), so the file calls answer "bad file
// descriptor" or "no such file", and standard input is empty.
//
// createWasi({ args, env, output }) returns { imports, suspending, setMemory }. `imports` are the
// module's `wasi_snapshot_preview1` functions. `suspending` names the ones that wait for the page
// (poll_oneoff), which the caller wraps in WebAssembly.Suspending. `output(text, stream)` receives
// what the program writes to standard output and error, a line at a time is up to the caller.
//
// Addresses are 32-bit in every WASI call, whatever the program's pointer size.

const ESUCCESS = 0, EBADF = 8, EINVAL = 28, ENOENT = 44, ENOSYS = 52;
const CLOCK_REALTIME = 0, CLOCK_MONOTONIC = 1;

// Splits what a program writes into lines, each stream on its own, and calls `emit(line, stream)` for
// each. `flush()` passes on what still has no newline, for a program that has ended.
export function lineOutput(emit) {
  const pending = new Map();
  return {
    write(text, stream = "stdout") {
      const lines = ((pending.get(stream) ?? "") + text).split("\n");
      pending.set(stream, lines.pop());
      for (const line of lines) emit(line, stream);
    },
    flush() {
      for (const [stream, rest] of pending) if (rest) emit(rest, stream);
      pending.clear();
    },
  };
}

// Thrown by proc_exit to unwind the program.
export class ProgramExit extends Error {
  constructor(code) { super(`the program exited with ${code}`); this.code = code; }
}

export function createWasi({ args = [], env = {}, output = () => {} } = {}) {
  let memory = null;
  const encoder = new TextEncoder();
  const view = () => new DataView(memory.buffer);
  const bytes = (at, length) => new Uint8Array(memory.buffer, Number(at), Number(length));
  const strings = list => list.map(text => encoder.encode(`${text}\0`));
  const argv = strings(args);
  const environ = strings(Object.entries(env).map(([key, value]) => `${key}=${value}`));

  function sizes(list, countAt, bytesAt) {
    const d = view();
    d.setUint32(Number(countAt), list.length, true);
    d.setUint32(Number(bytesAt), list.reduce((sum, item) => sum + item.length, 0), true);
    return ESUCCESS;
  }
  function fill(list, pointersAt, textAt) {
    const d = view();
    let text = Number(textAt);
    list.forEach((item, i) => {
      d.setUint32(Number(pointersAt) + i * 4, text, true);
      bytes(text, item.length).set(item);
      text += item.length;
    });
    return ESUCCESS;
  }
  // Decodes complete characters only, so a multi-byte one split across two writes survives.
  const streams = [null, new TextDecoder(), new TextDecoder()];
  function write(fd, iovecs, count, writtenAt) {
    if (fd !== 1 && fd !== 2) return EBADF;
    const d = view();
    let total = 0;
    for (let i = 0; i < Number(count); i++) {
      const base = Number(iovecs) + i * 8;
      const part = bytes(d.getUint32(base, true), d.getUint32(base + 4, true));
      total += part.length;
      const text = streams[fd].decode(part, { stream: true });
      if (text) output(text, fd === 1 ? "stdout" : "stderr");
    }
    d.setUint32(Number(writtenAt), total, true);
    return ESUCCESS;
  }
  const nanoseconds = clock => clock === CLOCK_REALTIME ? BigInt(Math.round(Date.now() * 1e6)) : BigInt(Math.round(performance.now() * 1e6));

  // poll_oneoff: clock subscriptions sleep (the page keeps running); descriptor ones are ready.
  async function poll(subscriptions, events, count, happenedAt) {
    const d = view();
    const done = [];
    let wait = null;
    for (let i = 0; i < Number(count); i++) {
      const at = Number(subscriptions) + i * 48;
      const userdata = d.getBigUint64(at, true);
      const type = d.getUint8(at + 8);
      if (type === 0) {
        const timeout = d.getBigUint64(at + 24, true);
        const absolute = (d.getUint16(at + 40, true) & 1) !== 0;
        const delta = absolute ? timeout - nanoseconds(d.getUint32(at + 16, true)) : timeout;
        const ms = Number(delta > 0n ? delta / 1_000_000n : 0n);
        wait = wait === null ? ms : Math.min(wait, ms);
        done.push({ userdata, type, clock: true, ms });
      } else done.push({ userdata, type, clock: false, ms: 0 });
    }
    if (wait !== null && !done.some(e => !e.clock)) await new Promise(resolve => setTimeout(resolve, wait));
    const ready = done.filter(e => !e.clock || e.ms <= (wait ?? 0));
    const out = view();
    ready.forEach((event, i) => {
      const at = Number(events) + i * 32;
      bytes(at, 32).fill(0);
      out.setBigUint64(at, event.userdata, true);
      out.setUint8(at + 10, event.type);
    });
    out.setUint32(Number(happenedAt), ready.length, true);
    return ESUCCESS;
  }

  const imports = {
    args_sizes_get: (count, size) => sizes(argv, count, size),
    args_get: (pointers, text) => fill(argv, pointers, text),
    environ_sizes_get: (count, size) => sizes(environ, count, size),
    environ_get: (pointers, text) => fill(environ, pointers, text),
    clock_time_get: (clock, _precision, at) => {
      if (clock > 3) return EINVAL;
      view().setBigUint64(Number(at), nanoseconds(clock === CLOCK_MONOTONIC ? CLOCK_MONOTONIC : CLOCK_REALTIME), true);
      return ESUCCESS;
    },
    clock_res_get: (_clock, at) => { view().setBigUint64(Number(at), 1000n, true); return ESUCCESS; },
    random_get: (at, length) => { globalThis.crypto.getRandomValues(bytes(at, length)); return ESUCCESS; },
    fd_write: write,
    fd_read: (fd, _iovecs, _count, readAt) => {
      if (fd !== 0) return EBADF;
      view().setUint32(Number(readAt), 0, true); // standard input is empty
      return ESUCCESS;
    },
    fd_close: () => EBADF,
    fd_seek: () => EBADF,
    fd_sync: () => EBADF,
    fd_fdstat_get: () => EBADF,
    fd_filestat_get: () => EBADF,
    fd_filestat_set_size: () => EBADF,
    fd_readdir: () => EBADF,
    fd_prestat_get: () => EBADF, // no preopened directories: the program finds none
    fd_prestat_dir_name: () => EBADF,
    path_open: () => ENOENT,
    path_filestat_get: () => ENOENT,
    path_create_directory: () => ENOSYS,
    path_remove_directory: () => ENOSYS,
    path_unlink_file: () => ENOENT,
    path_rename: () => ENOSYS,
    path_link: () => ENOSYS,
    path_readlink: () => ENOENT,
    poll_oneoff: poll,
    sock_accept: () => ENOSYS,
    sock_recv: () => ENOSYS,
    sock_send: () => ENOSYS,
    sock_shutdown: () => ENOSYS,
    sched_yield: () => ESUCCESS,
    proc_exit: code => { throw new ProgramExit(code); },
  };
  return {
    imports,
    suspending: new Set(["poll_oneoff"]),
    setMemory(value) { memory = value; },
    // Flushes a character a write left half finished.
    finish() {
      for (const fd of [1, 2]) {
        const rest = streams[fd].decode();
        if (rest) output(rest, fd === 1 ? "stdout" : "stderr");
      }
    },
  };
}
