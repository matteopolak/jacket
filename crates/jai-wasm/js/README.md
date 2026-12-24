# jaic browser compiler

> [!NOTE]
> This project is unofficial and is not affiliated with or endorsed by Thekla, Inc. or the official Jai project.

The jaic Jai compiler and interpreter, built for `wasm32-unknown-unknown`. The standard library is embedded in the module, so it needs no network or file access. The docs site embeds a playground built on it at https://jacket.matteopolak.com/playground.

| File | Contents |
| --- | --- |
| `jai_wasm.wasm` | Compiler, interpreter and language server. It takes no host imports. |
| `engine.mjs` | Optional JavaScript glue: `createEngine(bytes, { host, assets, storage, http, library })` returns `{ play(files, main, { budget }), lsp(message) }`. |
| `jaifmt-playground.jai` | Formatter driver. Run it with `play` to format `/workspace/main.jai`. |
| `aot_host.mjs`, `wasi_host.mjs`, `wasm_imports.mjs` | Not in the playground bundle: they run a game compiled ahead of time (`jacket build --target web`) on a page, with the same host files (see [the WebAssembly target](../../../docs/targets/wasm-target.md#web-builds)). `instantiateProgram(bytes, { host, assets, storage, http })` adapts the host functions to the module's imports and `run()` starts it. |
| `build-metadata.json` | Compiler commit, Rust toolchain and the module's SHA-256. |

```js
import { createEngine } from "./engine.mjs";
const engine = await createEngine(await (await fetch("jai_wasm.wasm")).arrayBuffer());
const result = engine.play({ "main.jai": "main :: () -> int { return 42; }" }, "main.jai");
// { exitCode: 42, stdout, stderr, output: [{ stream, text }], rendered, diagnostics }
```

`play` blocks until the program finishes, so call it from a Web Worker. Use `budget` to bound runaway programs. If it throws an error with `compilerCrashed` set, create a new engine.
