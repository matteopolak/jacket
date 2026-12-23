# WebAssembly

jacket compiles a program to a WebAssembly module in one of three shapes: a WASI command that a runtime such as wasmtime or node can start, a web page, or a bare module whose host calls its functions. Unoptimized builds come from `direct`, jacket's own code generator, and optimized ones (or `-backend llvm`) from LLVM. `wasm-ld` links both, so you need LLD installed (`brew install lld`, or `lld-23` on Debian and Ubuntu). jacket takes the `wasm-ld` next to its LLVM, then Homebrew's, then the one on `PATH`, unless `JAIC_LINKER` or `-linker` names one.

This is a different thing from the [browser compiler](../maintainers/README.md), which is jacket itself built for WebAssembly and interprets the programs you give it.

## A WASI command

`-os wasm` builds a 64-bit WASI preview 1 module. (`jacket build` takes the same options, and puts what it builds under `target/out`.) Given this program:

```jai fragment
#import "Basic";

main :: () {
    print("args: %\n", get_command_line_arguments());
    print("%-bit pointers\n", size_of(*void) * 8);
}
```

it can be built and started with the runner in the repository, which passes on stdio, the environment and the arguments, and exits with `main`'s status:

```sh
jaic hello.jai -os wasm -exe hello.wasm
node --no-warnings tools/wasi_run.ts hello.wasm a b
```

```text
args: ["hello.wasm", "a", "b"]
64-bit pointers
```

The runtime has to support Memory64, which means Node.js 24, Chrome or Edge 133, Firefox 134, Deno 2.2, Wasmtime 30, Safari Technology Preview 251, or anything later. For runtimes that don't, the triple `wasm32-wasi` builds a 32-bit module; [Other targets](../book/other-targets.md#webassembly) sets one up to run with `jacket run`.

## Web builds

```sh
jacket build --target web main.jai
npx serve target/out/web/debug
```

`--target web` writes a site: the module, an `index.html` and the JavaScript that loads it. `npx` comes with Node.js. Any other server works too if it sends `.mjs` files as JavaScript, which `python3 -m http.server` may not do on Windows. The module is 32-bit, which every browser with WebGPU and JSPI runs, Safari included, and `--target web64` builds a Memory64 one for Chrome 137 and later. A program that has to build for both casts the sizes and counts it hands to WebGPU to `Native_Size` ([pointer width](../extensions/webgpu.md#pointer-width)). A program in another folder of the project than its entry gets a site of its own, under `out/web/<profile>/<folder>`.

The page provides what a program needs from a browser: output, WebGPU, audio, the canvas, fetch, HTTP requests, WebSockets and storage. A program that waits, for the next frame, a fetch or a sleep, is suspended meanwhile, so the page stays responsive. The project's `assets` folder (without a project, the one beside the program) is copied into the site for `Extensions/Assets` to fetch from, and `window.jacket` holds the program's `state`, `exitCode` and `output` for tests.

A build file works as well, `jacket build --target web build.jai`, if it builds one program. Every workspace it creates gets the web target, and it has to write the program to the output folder given on the command line, which `get_build_options().output_path` reports. A build that writes no `.wasm` there, or several, gets no page. The [engine](../../examples/engine/README.md#in-the-browser)'s games are built this way.

## A bare module

With the triple `wasm64-unknown-unknown` (or `wasm32-unknown-unknown`) there is no runtime. The host calls your `#program_export` procedures directly, and a `#foreign` procedure is an import, from the module its `#system_library` names or from `env` without one. The program still needs a `main`, which may be empty:

```jai fragment
main :: () {}

#program_export
add :: (a: s64, b: s64) -> s64 #c_call {
    return a + b;
}
```

```sh
jaic lib.jai -target wasm64-unknown-unknown -O2 -exe lib.wasm
```

The module exports `memory`, `main` and `add`. A `#program_export` variable gets its name for the linker, but the module does not export it: give the host a procedure that returns its address. It also imports the few functions the language's runtime support calls, such as `write`, `malloc`, `realloc` and `exit`, from `env`, so the host has to supply something under those names.

## From a build program

```jai fragment
options.os_target = .WASM;
options.cpu_target = .CUSTOM;
options.llvm_options.target_system_triple = "wasm64-unknown-wasi";   // "wasi" adds the runtime
options.llvm_options.target_system_features = "+bulk-memory,+sign-ext";
options.additional_linker_arguments = .["-z", "stack-size=1048576"]; // passed to wasm-ld
```

`tests/compiler/native/wasm/build_wasi.jai` is a complete one. `-no_debug_info`, or `emit_debug_info = .NONE`, strips the debug information from the module.

The debug information is DWARF inside the module, with no source map, so a browser needs a DWARF extension for its debugger to show your source. `direct` describes procedures, lines, variables and types, but it gives fewer line positions than LLVM does; build with `-backend llvm` if you miss some. Without debug information a `direct` module's code is larger than LLVM's.

## C libraries

A WebAssembly program links C libraries built for its pointer width, which `tools/native_libs/build_native_libs.py --platform wasm-wasm32` (or `wasm-wasm64`) puts in `target/native-libs`. Their C code gets its memory, string, `qsort`, `strtol`, `strtoul` and `getenv` functions from the runtime. FreeType and HarfBuzz are the libraries that have such a build, and a release ships both for both widths. A program that uses another library jacket builds from source (stb, pl_mpeg, meshoptimizer and the like) does not link for wasm, and neither does one that uses FreeType or HarfBuzz when its archive is missing. FreeType uses `setjmp` and `longjmp`, which become WebAssembly exceptions, so a runtime without exception handling refuses to load a module that links it.
