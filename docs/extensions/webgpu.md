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

Natively, `webgpu_wait` loops `ProcessEvents`. In the browser, all threads share one host thread ([inline threads](../maintainers/compiler/interpreter.md)), so a timed `WaitAny` waits in 2 ms slices while other threads run.

## Native libraries

`generated.jai` declares the procedures `#foreign libwgpu`. `jaic -interp` loads the shared library from the native-libs directory ([native libraries](../maintainers/tools/native-libs.md)); built programs link the static one, with system libraries listed `link_always` in the per-OS files. Release archives ship wgpu-native ([releases](../tools/install.md)). In a checkout, run:

```sh
python3 tools/bindings/fetch_wgpu_native.py
```

From a worktree, point `jaic` at the checkout's libraries:

```sh
JAIC_NATIVE_LIBS=<checkout>/target/native-libs/macos-arm64 jaic examples/webgpu-triangle/main.jai -interp
```

## Embedding in a browser page

Browser embedders pass `createEngine(bytes, { host: createWebGPUHost({ canvas, output, onSurface }) })`, run with `playAsync`, and forward events with `host.input(event)`. When the page resizes the canvas, call `fitCanvas(canvas, event => host.input(event))` from `canvas_input.mjs` (or `host.resize(w, h)` with the new pixel size): `webgpu_canvas_size` then returns the new size and `Input` lists it in `get_window_resizes`. Without a host or `navigator.gpu`, `webgpu_available()` is false.

## Pointer width

A program for the browser (`jacket build --target web`) has 4-byte pointers (wasm32); `web64` and the playground have 8. `generate.py --module WebGPU` reads `webgpu.h` for both, so `size_t` is `Webgpu_Size` (`u32` or `u64`), as are the counts and sizes in structs and calls such as `wgpuQueueWriteBuffer`. Cast to `Webgpu_Size`, not `u64`. `webgpu_gen.py` writes the layouts the page host reads for both widths (`LAYOUTS` in `webgpu_bindings.generated.mjs`), and `test_webgpu_gen.py` checks them against the bindings' `#assert`s. The host takes the width from `memory.pointerSize`, which `aot_host.mjs` reads from the module (8 when absent).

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
5. For input, the page turns DOM events into canvas events with `attachCanvasInput` from `crates/jai-wasm/js/canvas_input.mjs` and posts them to `host.input`; `update_window_events` in `stdlib/Input/wasm-events.jai` reads them. A canvas resize is the event `CANVAS_RESIZE`, which becomes a resize record.

## Pointer widths

The C layouts depend on the width of a pointer and of `size_t`. `generated.jai` is read from `webgpu.h` for each CPU (including wasm32) and written once, with each difference in an `#if` on the CPU, and asserts the size and member offsets of every struct. Compiling for a 32-bit target gives `size_t` members and `WGPU_STRLEN` as `u32`; `Native_Size` names that type in the module's own code.

`webgpu_gen.py` writes the host's struct and callback-record layouts for 4-byte and 8-byte pointers, and `createWebGPUHost({ pointerBytes: 4 })` reads a wasm32 program's memory. The default is 8, the width of the playground's programs. `tools/bindings/test_webgpu_gen.py` checks the host's tables against the asserted layouts.

## Credits

`generated.jai` is generated from the `webgpu.h` of [webgpu-headers](https://github.com/webgpu-native/webgpu-headers) (BSD 3-Clause), whose license is `LICENSE-webgpu-headers` in `stdlib/Extensions/WebGPU/`. Natively the calls reach [wgpu-native](https://github.com/gfx-rs/wgpu-native) (MIT OR Apache-2.0), whose licenses ship in `licenses/wgpu-native/` of every release archive. See [Third-party material](../third-party.md) for every credit in the repository.
