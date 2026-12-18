# Changing WebGPU

Notes for changing the code behind [WebGPU](../../../extensions/webgpu.md).

## Making a change

The bindings come from the pinned webgpu-headers revision, which `tools/bindings/sources.json` records as `webgpu_headers` (the revision and the hashes of `webgpu.h` and `webgpu.yml`):

```
webgpu.h  --Bindings_Generator--> stdlib/Extensions/WebGPU/generated.jai         types, enums, flags, defaults, #foreign procs
                                  stdlib/Extensions/WebGPU/generated-native.jai  the two procedures the browser defines itself
webgpu.yml --tools/bindings/webgpu_gen.py--> stdlib/Extensions/WebGPU/generated_wasm.jai       callback dispatch and record (browser)
                                             crates/jai-wasm/js/webgpu_bindings.generated.mjs  struct layouts (4- and 8-byte pointers), enum strings
```

```sh
PYTHONPATH=tools python3 tools/bindings/generator/generate.py --module WebGPU
PYTHONPATH=tools python3 tools/bindings/webgpu_gen.py [--yml webgpu.yml]
PYTHONPATH=tools python3 tools/bindings/fetch_wgpu_native.py [--platform windows-arm64] [--out DIR] [--force]
```

- The header gives the declarations, the defaults of every struct (its `*_INIT` macros: `length: u64 = WGPU_STRLEN`, a chained struct's `sType`), the flag types (`static const WGPUBufferUsage WGPUBufferUsage_CopyDst`), `WGPU_STRLEN` and `WGPU_DEPTH_CLEAR_VALUE_UNDEFINED` (a NaN). `generate.py` reads all of them with Bindings_Generator.
- `generate.py` reads the header once for each Linux CPU of the stdlib and once for wasm32 (`--target=wasm32-unknown-unknown`, with the x86 `math.h` standing in for the WebAssembly C library, which no pin provides: `webgpu.h` takes only `NAN` from it), and writes the readings as one file with each difference under an `#if` on the CPU. Every struct has asserted sizes and offsets, so a layout that a target reads differently fails to compile.
- Only the browser needs `webgpu.yml`, for what the header does not say: which callback each request delivers to and the order of its arguments (`generated_wasm.jai`), and how JavaScript reads a member (an enum's strings, whether a pointer is an object handle or a struct, which value means "undefined"). Those are the two files `webgpu_gen.py` writes.
- New webgpu-headers revision: update the pins in `sources.json` (`webgpu_headers`: the revision and the hashes of `webgpu.h` and `webgpu.yml`; `wgpu_native`: the tag, the asset hashes and the hash of `Cargo.lock` and the licences built from it), run both generators, then review `OVERRIDES` and `STRUCT_FIXUPS` in `webgpu_host.mjs`. Generated Jai must stay jaifmt-formatted. The pin must be the revision wgpu-native was built from, since webgpu.h is pre-1.0.
- C and JS APIs differ somewhere new: add an `OVERRIDES` entry (whole call) or a `STRUCT_FIXUPS` entry (one dictionary). Do not add generator special cases.
- New wgpu-native release with undefined symbols: add the system library to that platform's `link_always`.

## Tests

They run in the `stdlib-runtime`, `windows-native` and `scripting-wasm` jobs of `.github/workflows/ci.yml`.

- `stdlib/Extensions/WebGPU/tests/driven/headless.jai` covers a triangle into a texture with a pixel check, compute, readback, an invalid shader in an error scope, and a null surface. `window.jai` runs through `PYTHONPATH=tools python3 tools/bindings/run_webgpu_native.py --jaic target/debug/jaic [--test window --frames 120] [--require-adapter]`. Exit 77 means no adapter.
- The host bridge runs against a mock WebGPU plus `tests/driven/bridge.jai`: `node --experimental-wasm-jspi tools/bindings/test_webgpu_host.ts`. Set `JAI_WASM_DIR` for the end-to-end part.
- Generator rules, and the host's layout tables against the asserted layouts of both pointer widths: `PYTHONPATH=tools python3 tools/bindings/test_webgpu_gen.py`.
- Every doc example on wasm32: from `stdlib/Extensions/WebGPU`, `jacket test --runner "node --no-warnings <checkout>/tools/wasi_run.ts" -- -target wasm32-wasi`.
- Browser bundle packaging: `tools/browser/check_browser_release.ts`.
- Bridge memory: `cargo test -p jai-wasm`.
- UI image composition: `PYTHONPATH=tools python3 tools/bindings/run_webgpu_native.py --jaic target/debug/jaic --test ui-images --require-adapter`. The UI-owned `stdlib/Extensions/UI/tests/driven/images.jai` exercises production image uploads and RGBA readback without a window.
- UI drawn offscreen: `PYTHONPATH=tools python3 tools/bindings/run_webgpu_native.py --jaic target/debug/jaic --test ui-gpu --require-adapter`. `stdlib/Extensions/UI/tests/driven/gpu.jai` draws the texture pane, shapes, gradients and shadows offscreen and checks bind-group caching, image uploads and one GPU shared by two renderers. A test that calls the renderer belongs in `driven/`, because the module tests link no wgpu-native.
  - The runner tries the software fallback only after exit 77 (no adapter); an assertion, device failure or timeout fails immediately.
  - Linux and Windows CI require an adapter. macOS may explicitly skip when neither adapter selection succeeds.
  - Software adapter pixel assertions validate the rendering pipeline; hardware Metal and window presentation are separate checks.
