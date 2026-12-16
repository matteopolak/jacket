# WebGPU

`Extensions/WebGPU` is the standard WebGPU C API (`webgpu.h`): every type, enum, struct, callback and `wgpu*` procedure, plus helpers for windows, adapters, mapping and error scopes.

Natively the procedures call [wgpu-native](https://github.com/gfx-rs/wgpu-native); in the browser playground they forward to the page's WebGPU. Both sides are generated from webgpu-headers' `webgpu.yml`, so code that only talks to the GPU (`examples/webgpu-compute`) runs in both places. Surfaces differ: `webgpu_create_surface` takes a `Window_Creation` window and is native only, while the playground binds `wgpuInstanceCreateSurface(instance, null)` to its own canvas.

```jai
#import "Extensions/WebGPU";

if !webgpu_available() return;                       // true natively; in the browser only with a WebGPU host
surface := webgpu_create_surface(instance, window);  // null window = null surface: check it
format  := webgpu_surface_format(surface, adapter);  // pass srgb = true only if the shader writes linear colour
// ... adapter/device via webgpu_request_adapter / webgpu_request_device, then render
webgpu_present(surface);
```

Examples: `webgpu-triangle` and `webgpu-raymarch` (native only), `webgpu-compute`, and `textured-cube`, which uses depth and a PNG loaded with [Assets](assets.md) and decoded with [Image](image.md) and runs natively and in the playground. `webgpu-raymarch` and `raymarch-gpu` share one WGSL scene, `examples/raymarch-gpu/scene.jai`.

| Where | Backend | Surface |
| --- | --- | --- |
| macOS | Metal | `Window_Creation` window (`CAMetalLayer`) |
| Linux | Vulkan | Xlib window |
| Windows | D3D12 | HWND |
| Browser playground | browser WebGPU | the Render tab (`OffscreenCanvas` in the worker); needs WebGPU in workers and JSPI, so Chrome/Edge 137+ draw and Firefox/Safari report `webgpu_available()` false |

## Helpers

These are in `module.jai`.

- `webgpu_create_surface` has per-OS code in `macos.jai`, `windows.jai` and `linux.jai`. wgpu-native aborts on most calls with a null surface, so check the result.
- `webgpu_surface_format` picks the surface format. macOS prefers an sRGB format and browsers do not, so the same shader looks different without it.
- `webgpu_request_adapter` and `webgpu_request_device` request the adapter and device.
- `webgpu_map_buffer` maps a buffer.
- `webgpu_read_texture` copies a 2D texture to the CPU as packed rows. It waits, so use it for screenshots and tests.
- `webgpu_pop_error_scope` pops an error scope.
- `webgpu_present` presents the surface.
- `webgpu_window_size` (native) and `webgpu_canvas_size` (browser) give the size.
- `WEBGPU_SURFACE_OCCLUDED` is wgpu-native's status for a non-visible Metal window. Skip the frame and do not reconfigure.

Callback strings are valid only during the callback, so the helpers copy them.

### Callback modes

- `WaitAnyOnly` runs only in `WaitAny` on that future.
- `AllowProcessEvents` runs in `ProcessEvents` or `WaitAny`.
- `AllowSpontaneous` may run on any thread natively. In the browser it runs only inside `ProcessEvents`, `WaitAny` or `webgpu_present`.

A browser loop that calls none of those never yields to the page.

### Waiting

Natively, `webgpu_wait` loops `ProcessEvents`. In the browser, all threads share one host thread ([inline threads](../compiler/interpreter.md)), so a timed `WaitAny` waits in 2 ms slices while other threads run.

## Native libraries

`generated.jai` declares the procedures `#foreign libwgpu`. `jaic -interp` loads the shared library from the native-libs directory ([native libraries](../tools/native-libs.md)); built programs link the static one, with system libraries listed `link_always` in the per-OS files. Release archives ship wgpu-native ([releases](../tools/releases.md)). In a checkout, run:

```sh
PYTHONPATH=tools python3 tools/bindings/fetch_wgpu_native.py
```

From a worktree, point `jaic` at the checkout's libraries:

```sh
JAIC_NATIVE_LIBS=<checkout>/target/native-libs/macos-arm64 jaic examples/webgpu-triangle/main.jai -interp
```

## Embedding in a browser page

Browser embedders pass `createEngine(bytes, { host: createWebGPUHost({ canvas, output, onSurface }) })`, run with `playAsync`, and forward events with `host.input(event)` and `host.resize(w, h)`. Without a host or `navigator.gpu`, `webgpu_available()` is false.

## Pitfalls

- wgpu-native aborts on `wgpuDevicePushErrorScope(device, .Internal)`. Use `.Validation` or `.OutOfMemory`, and the uncaptured-error callback.
- `WGPUBool` is 4 bytes.
- Native callbacks are `#c_call`. Use `push_context` to print.
- JSPI is Chromium-only.

## How the browser path works

The program runs in the interpreter inside `jai_wasm.wasm`, in a worker that owns an `OffscreenCanvas`.

1. A `#foreign` procedure the sandbox lacks goes to `crates/jai-wasm/src/host_bridge.rs`, which offers it to the page by name with 64-bit slot arguments. Structs are pointers into module memory that JS reads in place, and every address and length is range-checked.
2. `crates/jai-wasm/js/webgpu_host.mjs` interprets the generated tables, turns C structs into JS dictionaries and calls the same-named method. Objects cross as reference-counted integer handles. `OVERRIDES` covers API differences: surfaces, mapping, `writeBuffer` argument order and device callbacks.
3. If a host function returns a promise, the bridge calls `jai_host.wait`, a `WebAssembly.Suspending` function, so JSPI suspends the whole module until the promise settles.
4. JS cannot call Jai, so callbacks are queued. A callback-taking function returns a `WGPUFuture`, and `wgpuInstanceProcessEvents` and `WaitAny` in `wasm.jai` wait, poll finished records and dispatch them.
5. For input, the page posts canvas events, which `stdlib/Input/wasm.jai` reads.

## Tests

They run in the `stdlib-runtime`, `windows-native` and `scripting-wasm` jobs of `.github/workflows/ci.yml`.

- `stdlib/Extensions/WebGPU/tests/driven/headless.jai` covers a triangle into a texture with a pixel check, compute, readback, an invalid shader in an error scope, and a null surface. `window.jai` runs through `PYTHONPATH=tools python3 tools/bindings/run_webgpu_native.py --jaic target/debug/jaic [--test window --frames 120] [--require-adapter]`. Exit 77 means no adapter.
- The host bridge runs against a mock WebGPU plus `tests/driven/bridge.jai`: `node --experimental-wasm-jspi tools/bindings/test_webgpu_host.ts`. Set `JAI_WASM_DIR` for the end-to-end part.
- Generator rules: `PYTHONPATH=tools python3 tools/bindings/test_webgpu_gen.py`.
- Browser bundle packaging: `tools/browser/check_browser_release.ts`.
- Bridge memory: `cargo test -p jai-wasm`.
- UI image composition: `PYTHONPATH=tools python3 tools/bindings/run_webgpu_native.py --jaic target/debug/jaic --test ui-images --require-adapter`. The UI-owned `stdlib/Extensions/UI/tests/driven/images.jai` exercises production image uploads and RGBA readback without a window.
  - The runner tries the software fallback only after exit 77 (no adapter); an assertion, device failure or timeout fails immediately.
  - Linux and Windows CI require an adapter. macOS may explicitly skip when neither adapter selection succeeds.
  - Software adapter pixel assertions validate the rendering pipeline; hardware Metal and window presentation are separate checks.

## Credits

`generated.jai` is generated from the `webgpu.h` of [webgpu-headers](https://github.com/webgpu-native/webgpu-headers) (BSD 3-Clause), whose license is `LICENSE-webgpu-headers` in `stdlib/Extensions/WebGPU/`. Natively the calls reach [wgpu-native](https://github.com/gfx-rs/wgpu-native) (MIT OR Apache-2.0), whose licenses ship in `licenses/wgpu-native/` of every release archive. See [Third-party material](../third-party.md) for every credit in the repository.

## Changing it

The bindings come from the pinned webgpu-headers revision, which `tools/bindings/sources.json` records as `webgpu_headers` (the revision and the hashes of `webgpu.h` and `webgpu.yml`):

```
webgpu.h  --Bindings_Generator--> stdlib/Extensions/WebGPU/generated.jai         types, enums, flags, defaults, #foreign procs
                                  stdlib/Extensions/WebGPU/generated-native.jai  the two procedures the browser defines itself
webgpu.yml --tools/bindings/webgpu_gen.py--> stdlib/Extensions/WebGPU/generated_wasm.jai       callback dispatch (browser)
                                             crates/jai-wasm/js/webgpu_bindings.generated.mjs  struct layouts, enum strings
```

```sh
PYTHONPATH=tools python3 tools/bindings/native/generate.py --module WebGPU
PYTHONPATH=tools python3 tools/bindings/webgpu_gen.py [--yml webgpu.yml]
PYTHONPATH=tools python3 tools/bindings/fetch_wgpu_native.py [--platform windows-arm64] [--out DIR] [--force]
```

- The header gives the declarations, the defaults of every struct (its `*_INIT` macros: `length: u64 = WGPU_STRLEN`, a chained struct's `sType`), the flag types (`static const WGPUBufferUsage WGPUBufferUsage_CopyDst`), `WGPU_STRLEN` and `WGPU_DEPTH_CLEAR_VALUE_UNDEFINED` (a NaN). `generate.py` reads all of them with Bindings_Generator.
- Only the browser needs `webgpu.yml`, for what the header does not say: which callback each request delivers to and the order of its arguments (`generated_wasm.jai`), and how JavaScript reads a member (an enum's strings, whether a pointer is an object handle or a struct, which value means "undefined"). Those are the two files `webgpu_gen.py` writes.
- New webgpu-headers revision: update the pins in `sources.json` (`webgpu_headers`: the revision and the hashes of `webgpu.h` and `webgpu.yml`; `wgpu_native`: the tag, the asset hashes and the hash of `Cargo.lock` and the licences built from it), run both generators, then review `OVERRIDES` and `STRUCT_FIXUPS` in `webgpu_host.mjs`. Generated Jai must stay jaifmt-formatted. The pin must be the revision wgpu-native was built from, since webgpu.h is pre-1.0.
- C and JS APIs differ somewhere new: add an `OVERRIDES` entry (whole call) or a `STRUCT_FIXUPS` entry (one dictionary). Do not add generator special cases.
- New wgpu-native release with undefined symbols: add the system library to that platform's `link_always`.
