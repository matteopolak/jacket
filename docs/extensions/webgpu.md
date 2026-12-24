# WebGPU

`Extensions/WebGPU` is the standard WebGPU C API (`webgpu.h`), every type, enum, struct, callback and `wgpu*` procedure, with helpers for windows, adapters, mapping and error scopes. Natively the calls reach [wgpu-native](https://github.com/gfx-rs/wgpu-native) and in the browser playground they forward to the page's WebGPU, both sides generated from webgpu-headers' `webgpu.yml`, so code that only talks to the GPU runs in both. This one writes a buffer and reads it back without a window:

```jai
#import "Basic";
#import "Extensions/WebGPU";

main :: () {
    if !webgpu_available() return;                    // false in a browser without WebGPU
    instance := wgpuCreateInstance(null);
    adapter := webgpu_request_adapter(instance);
    if !adapter exit(1);
    device := webgpu_request_device(instance, adapter);
    queue := wgpuDeviceGetQueue(device);

    desc: WGPUBufferDescriptor;
    desc.size = 4 * size_of(u32);
    desc.usage = .MapRead | .CopyDst;
    buffer := wgpuDeviceCreateBuffer(device, *desc);

    values := u32.[1, 2, 3, 4];
    wgpuQueueWriteBuffer(queue, buffer, 0, values.data, desc.size);
    wgpuQueueSubmit(queue, 0, null);

    if !webgpu_map_buffer(instance, buffer, .Read) exit(1);
    mapped := cast(*u32) wgpuBufferGetConstMappedRange(buffer, 0, desc.size);
    for 0..3  print("% ", mapped[it]);
    print("\n");
    wgpuBufferUnmap(buffer);
}
```

```text
1 2 3 4 
```

Surfaces differ: `webgpu_create_surface` takes a `Window_Creation` window and is native only, while the playground binds `wgpuInstanceCreateSurface(instance, null)` to its own canvas. With a window the start is:

```jai fragment
surface := webgpu_create_surface(instance, window);     // null window gives a null surface: check it
format  := webgpu_surface_format(surface, adapter);     // srgb = true only if the shader writes linear colour
// ... request the adapter and device, then render
webgpu_present(surface);
```

The examples are `webgpu-triangle` and `webgpu-raymarch` (native only), `webgpu-compute` and `textured-cube`, which uses depth and a PNG loaded with [Assets](assets.md) and decoded with [Image](image.md) and runs natively and in the playground; `webgpu-raymarch` and `raymarch-gpu` share one WGSL scene.

| Where | Backend | Surface |
| --- | --- | --- |
| macOS | Metal | `Window_Creation` window (`CAMetalLayer`) |
| Linux | Vulkan | Xlib window |
| Windows | D3D12 | HWND |
| Browser playground | browser WebGPU | the Render tab (`OffscreenCanvas` in the worker); needs WebGPU in workers and JSPI, so Chrome and Edge 137+ draw and Firefox and Safari report `webgpu_available()` false |

## Helpers

`webgpu_create_surface` has per-system code, and in the browser it ignores the window and returns the canvas's surface. wgpu-native aborts on most calls with a null surface, so check it. `webgpu_surface_format` picks the format (macOS prefers sRGB and browsers don't, so one shader looks different without it), `webgpu_request_adapter` and `webgpu_request_device` get those, `webgpu_map_buffer` maps, `webgpu_read_texture` copies a 2D texture to packed rows on the CPU, waiting, for screenshots and tests, `webgpu_pop_error_scope` pops, `webgpu_present` presents and `webgpu_window_size` (native) or `webgpu_canvas_size` (browser) give the size. `WEBGPU_SURFACE_OCCLUDED` is wgpu-native's status for an invisible Metal window: skip the frame and don't reconfigure. Callback strings live only during the callback, so the helpers copy them.

`WaitAnyOnly` callbacks run only in `WaitAny` on their future, `AllowProcessEvents` in `ProcessEvents` or `WaitAny` and `AllowSpontaneous` on any thread natively but only in `ProcessEvents`, `WaitAny` or `webgpu_present` in the browser, so a browser loop calling none of them never yields to the page. Natively `webgpu_wait` loops `ProcessEvents`; in the browser all threads share one host thread, so a timed `WaitAny` waits in 2 ms slices while others run.

## Native libraries

`generated.jai` declares the procedures `#foreign libwgpu`: `jaic -interp` loads the shared library from the native libraries directory and built programs link the static one, with system libraries `link_always` in the per-system files. Release archives ship wgpu-native ([releases](../tools/install.md)); in a checkout run `python3 tools/bindings/fetch_wgpu_native.py`, and from a worktree point `jaic` at the checkout's libraries:

On Windows, wgpu-native needs Microsoft's Visual C++ runtime, both under `jaic -interp` and in a built program, so the machine that runs either has it installed or has its DLL beside the program: `winget install Microsoft.VCRedist.2015+.x64` (`Microsoft.VCRedist.2015+.arm64` on Arm).

```sh
JAIC_NATIVE_LIBS=<checkout>/target/native-libs/macos-arm64 jaic examples/webgpu-triangle/main.jai -interp
```

## In a browser page

An embedder passes `createEngine(bytes, { host: createWebGPUHost({ canvas, output, onSurface }) })`, runs with `playAsync` and forwards events with `host.input(event)`; when the page resizes the canvas, `fitCanvas(canvas, event => host.input(event))` from `canvas_input.mjs` (or `host.resize(w, h)`) makes `webgpu_canvas_size` return the new size and `get_window_resizes` list it. Without a host or `navigator.gpu`, `webgpu_available()` is false.

## Pointer width

A program built with `jacket build --target web` has 4-byte pointers (wasm32) and `web64` and the playground 8. `generate.py --module WebGPU` reads `webgpu.h` for every CPU, writing `generated.jai` once with each difference in an `#if`, so `size_t` is `Native_Size` (`u32` or `u64`), as are counts and sizes in structs and calls such as `wgpuQueueWriteBuffer`; cast to `Native_Size`, not `u64`. `webgpu_gen.py` writes the host's layouts for both widths (`LAYOUTS` in `webgpu_bindings.generated.mjs`), which `test_webgpu_gen.py` checks against the bindings' `#assert`s, and the host takes the width from `memory.pointerSize` (8 when absent, and `createWebGPUHost({ pointerBytes: 4 })` reads wasm32).

wgpu-native aborts on `wgpuDevicePushErrorScope(device, .Internal)`, so use `.Validation` or `.OutOfMemory` and the uncaptured error callback; `WGPUBool` is 4 bytes; native callbacks are `#c_call`, so use `push_context` to print.

## How the browser path works

The program runs in the interpreter inside `jai_wasm.wasm` in a worker that owns an `OffscreenCanvas`. A `#foreign` procedure the sandbox lacks goes to `crates/jai-wasm/src/host_bridge.rs`, which offers it to the page by name with 64-bit slot arguments, structs being pointers into module memory that JavaScript reads in place, every address and length range-checked. `crates/jai-wasm/js/webgpu_host.mjs` interprets the generated tables, turns C structs into dictionaries and calls the same-named method, objects crossing as reference-counted integer handles and `OVERRIDES` covering surfaces, mapping, `writeBuffer`'s argument order and device callbacks. A promise makes the bridge call `jai_host.wait`, a `WebAssembly.Suspending` function, so JSPI suspends the module until it settles. JavaScript can't call Jai, so callbacks are queued: a callback-taking function returns a `WGPUFuture` and `wgpuInstanceProcessEvents` and `WaitAny` in `wasm.jai` wait and dispatch finished records. For input the page turns DOM events into canvas events with `attachCanvasInput` and posts them to `host.input`, `update_window_events` in `stdlib/Input/wasm-events.jai` reads them and a resize is the `CANVAS_RESIZE` event.

## Credits

`generated.jai` comes from the `webgpu.h` of [webgpu-headers](https://github.com/webgpu-native/webgpu-headers) (BSD 3-Clause, `LICENSE-webgpu-headers` in `stdlib/Extensions/WebGPU/`), and native calls reach [wgpu-native](https://github.com/gfx-rs/wgpu-native) (MIT OR Apache-2.0), whose licenses are in `licenses/wgpu-native/` of every release archive. See [Third-party material](../third-party.md).
