// Runs a WASI command module built by `jaic -os wasm` under node's WASI (preview 1), with
// this process's stdin, stdout, stderr and environment, and exits with the module's exit code.
// The module sees the host's file system: `/` is pre-opened, and `PWD` names this process's
// working directory, which Wasi_Runtime starts from (WASI itself has no working directory).
// `/tmp` is a separate preopen of the host's real temporary directory (TMPDIR on
// Unix). This also avoids routing temporary files through a host `/tmp` symlink.
// Usage: node --no-warnings tools/wasi_run.ts [--unknown-imports-trap] module.wasm [args...]
// Needs node 24 or newer: jaic's modules use 64-bit memory (Memory64).
//
// A trap (`unreachable`, an out-of-bounds access, a stack overflow) prints `wasm trap: ...` and
// exits 134, like an abort. A module that imports something the host lacks prints
// `wasm link error: ...` and exits 127, unless `--unknown-imports-trap` (as in wasmtime) resolves
// each missing function import to one that traps when called. See docs/targets/wasm-target.md.
import { readFileSync, realpathSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { WASI } from 'node:wasi';

let options = process.argv.slice(2);
const trapUnknown = options[0] === '--unknown-imports-trap';
if (trapUnknown) options = options.slice(1);
const [path, ...rawArgs] = options;
// A WASI module has no drive letters: `/` is the root of the current drive on Windows, so a
// path on that drive (`D:\a\b`, `D:/a/b`) is given as `/a/b`.
const guestPath = (text: string) => {
  if (process.platform !== 'win32') return text;
  const drive = /^([A-Za-z]):[\\/]/.exec(text);
  const here = /^([A-Za-z]):/.exec(process.cwd());
  if (!drive || !here || drive[1].toLowerCase() !== here[1].toLowerCase()) return text;
  return text.slice(2).replaceAll('\\', '/');
};
const args = rawArgs.map(guestPath);
// The temporary directory as a plain path. Tools that pass canonical Windows paths (`\\?\C:\tmp`) set
// TMPDIR that way, and `realpathSync` cannot resolve through the prefix: it fails on the drive, `C:`.
const hostTemporary = () => {
  const directory = tmpdir();
  return realpathSync(
    process.platform === 'win32' ? directory.replace(/^\\\\\?\\(?=[A-Za-z]:)/, '') : directory,
  );
};
if (!path) {
  console.error('usage: node tools/wasi_run.ts [--unknown-imports-trap] module.wasm [args...]');
  process.exit(2);
}
const wasi = new WASI({
  version: 'preview1',
  args: [path, ...args],
  env: { ...process.env, PWD: guestPath(process.cwd()) },
  preopens: { '/': '/', '/tmp': hostTemporary() },
  returnOnExit: true,
});
const module = await WebAssembly.compile(readFileSync(path));
// Name every import WASI does not provide (an `env` import is a C function nothing defined),
// rather than node's error about the first missing import module.
const provided = wasi.getImportObject() as Record<string, Record<string, WebAssembly.ImportValue>>;
const absent = WebAssembly.Module.imports(module).filter(
  (i) => !(i.module in provided) || !(i.name in (provided[i.module] ?? {})),
);
if (trapUnknown) {
  for (const fn of absent.filter((i) => i.kind === 'function')) {
    (provided[fn.module] ??= {})[fn.name] = () => {
      throw new WebAssembly.RuntimeError(`called the missing import ${fn.module}.${fn.name}`);
    };
  }
}
const missing = absent
  .filter((i) => !trapUnknown || i.kind !== 'function')
  .map((i) => `${i.module}.${i.name}`);
if (missing.length) {
  console.error(`wasm link error: missing imports ${missing.join(', ')}`);
  process.exit(127);
}
let instance: WebAssembly.Instance;
try {
  instance = await WebAssembly.instantiate(module, provided);
} catch (e) {
  if (!(e instanceof WebAssembly.LinkError)) throw e;
  console.error(`wasm link error: ${e.message}`);
  process.exit(127);
}
try {
  process.exitCode = wasi.start(instance);
} catch (e) {
  if (!(e instanceof WebAssembly.RuntimeError || e instanceof RangeError)) throw e;
  console.error(`wasm trap: ${e.message}`);
  process.exitCode = 134;
}
