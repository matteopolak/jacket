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
| `-target wasm32-unknown-web` (or `wasm64`) | Wasi_Runtime added, and the page's host procedures are imports ([web builds](#web-builds)) |
| `-no_debug_info` | `--strip-debug` |
| `JAIC_LINKER`, `-linker` | path of `wasm-ld`; else the LLVM install's `bin/` ([LLVM setup](../maintainers/tools/llvm-setup.md#where-jaic-finds-llvm)), Homebrew `lld`, then `PATH` |

Install LLD with `brew install lld` or Debian's `lld-23`. Runtimes need Memory64: Node.js 24, Chrome/Edge 133, Firefox 134, Deno 2.2, Wasmtime 30, Safari Technology Preview 251 or later.

## Web builds

A WASI command runs without a page, so `Wasi_Runtime` defines the page's host procedures itself and says they are absent: `jai_host_provides` answers 0, and the asset and WebSocket calls fail. A program a web page runs wants the page to answer them. With a `web` triple (`wasm64-unknown-web`, `wasm32-unknown-web`) the runtime leaves those out, so the module imports them from `env` beside the WebGPU, audio and canvas calls, and the page provides them and WASI. `jacket build --target web` builds this way and writes a site:

```sh
jacket build --target web main.jai          # target/out/web/debug/: <name>.wasm, index.html, loader.mjs and the JavaScript it imports
python3 -m http.server -d target/out/web/debug
```

A build file (`build.jai`) that makes one program works too: `jacket build --target web build.jai`. The target applies to every workspace the file creates (`get_build_options(w)` reports the triple), and the site gets the one `.wasm` the build wrote to the output folder, named by the file. The file must write its program to the folder on the command line (`-output_path`, which `get_build_options()` reports); a build that writes none or several has no page. The engine's `Script_Build` does this.

The module is 32-bit (`wasm32-unknown-web`), which every browser with WebGPU and JSPI runs, Safari included. `jacket build --target web64` builds a Memory64 module (`wasm64-unknown-web`) for browsers that have it (Chrome 137 or later). The page reads the program's pointer width from its memory, and the WebGPU host reads struct layouts for that width ([WebGPU](../extensions/webgpu.md#pointer-width)). A program that must build for both casts sizes and counts of the C API to `Webgpu_Size`, not `u64`. The program waits for the page without blocking it: the next frame, a fetch and a sleep suspend it. The `assets/` folder of the project (else beside the program) is copied to the site, and `Extensions/Assets` fetches from it. The page keeps `window.jacket` (`state`, `exitCode`, `output`) for tests. The engine's games build this way; see [the engine docs](../engine.md#in-the-browser).

## C libraries

A wasm program links C libraries built for its memory width from `target/native-libs/wasm-wasm32` or `wasm-wasm64` ([native libraries](../maintainers/tools/native-libs.md)). The runtime gives their C code the C library functions they call: memory, strings, `qsort`, `strtol`, `getenv`.

C code that uses setjmp and longjmp (FreeType) is compiled with `-mexception-handling -mllvm -wasm-enable-sjlj -mllvm -wasm-use-legacy-eh=true`, so a longjmp is a WebAssembly exception in the encoding Node 24 and current Chrome, Firefox and Safari all run. A module that links such a library needs exception handling: a runtime without it refuses to load the module, and there is no build without it.

C++ libraries (HarfBuzz) build without a C++ standard library: `tools/native_libs/wasm/cxx/` holds the few headers they include.

## Requirements

LLVM with the WebAssembly target, `wasm-ld`, node 24 for tests. Internal: `crates/jaic-llvm` (`lower.rs`, `wasm.rs`), `crates/jaic/src/ir/green.rs`, `crates/jaic/src/abi.rs`, `stdlib/internal/wasi-runtime`.
