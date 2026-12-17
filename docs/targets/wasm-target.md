# WebAssembly target

`jaic` compiles a program to a WebAssembly module: LLVM generates wasm64 (Memory64) or wasm32 code and `wasm-ld` links it. With `-os wasm` the module is a WASI preview 1 command that runs under node, wasmtime or a browser with a WASI shim. With a bare `wasm64-unknown-unknown` triple the host supplies imports and calls exports directly.

This is separate from the [browser compiler](../maintainers/browser-bundle.md), which is the compiler itself built to wasm32 and interprets programs whose target is `OS == .WASM`.

```sh
jacket build hello.jai -os wasm -exe hello.wasm            # WASI command; Wasi_Runtime is added
node --no-warnings tools/wasi_run.ts hello.wasm a b       # stdio/env/args, exits with main's status
jacket build lib.jai -target wasm64-unknown-unknown -O2 -exe lib.wasm   # no runtime
```

From a metaprogram:

```jai
options.os_target = .WASM;
options.cpu_target = .CUSTOM;
options.llvm_options.target_system_triple = "wasm64-unknown-wasi";   // "wasi": add Wasi_Runtime
options.llvm_options.target_system_features = "+bulk-memory,+sign-ext";
options.additional_linker_arguments = .["-z", "stack-size=1048576"];  // passed to wasm-ld
```

`tests/compiler/native/wasm/build_wasi.jai` is a complete example.

## Settings and runtime requirements

| Setting | Effect |
| --- | --- |
| `-os wasm` | `wasm64-unknown-wasi`, Wasi_Runtime added |
| `-target wasm64-unknown-unknown` | no runtime |
| `-no_debug_info` | `--strip-debug` |
| `JAIC_LINKER`, `-linker` | path of `wasm-ld`; else the LLVM install's `bin/` ([LLVM setup](../maintainers/tools/llvm-setup.md#where-jaic-finds-llvm)), Homebrew `lld`, then `PATH` |

Install LLD with `brew install lld` or Debian's `lld-23`. Runtimes need Memory64: Node.js 24, Chrome/Edge 133, Firefox 134, Deno 2.2, Wasmtime 30, Safari Technology Preview 251 or later.

## Requirements

LLVM with the WebAssembly target, `wasm-ld`, node 24 for tests. Internal: `crates/jaic-llvm` (`lower.rs`, `wasm.rs`, `green.rs`), `crates/jaic/src/abi.rs`, `stdlib/Extensions/Wasi_Runtime`.
