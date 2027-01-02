# WebGPU

`Extensions/WebGPU` is the standard WebGPU C API, `webgpu.h`, with helpers for windows, adapters, buffer mapping and error scopes. Natively the calls reach [wgpu-native](https://github.com/gfx-rs/wgpu-native) and in the browser playground they go to the page's WebGPU, so code that only talks to the GPU runs in both. Pick it for GPU work that should look the same on every platform; for a user interface, [UI](ui.md) draws on top of it for you. This program writes a buffer and reads it back without a window:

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

## Drawing to a window

`webgpu_create_surface` takes a `Window_Creation` window natively. In the browser it ignores the window and returns the page's canvas.

```jai fragment
surface := webgpu_create_surface(instance, window);     // null window gives a null surface: check it
format  := webgpu_surface_format(surface, adapter);     // srgb = true only if the shader writes linear colour
// ... request the adapter and device, then render
webgpu_present(surface);
```

Check the surface for null, since wgpu-native aborts on most calls with a null one. macOS prefers an sRGB format and browsers don't, so a shader can look different between them. When a Metal window is invisible the surface status is `WEBGPU_SURFACE_OCCLUDED`: skip the frame without reconfiguring.

| Where | Backend | Surface |
| --- | --- | --- |
| macOS | Metal | `Window_Creation` window (`CAMetalLayer`) |
| Linux | Vulkan | Xlib window |
| Windows | D3D12 | HWND |
| Browser playground | browser WebGPU | the Render tab (`OffscreenCanvas` in the worker); needs WebGPU in workers and JSPI, so Chrome and Edge 137+ draw and Firefox and Safari report `webgpu_available()` false |

Other helpers read a 2D texture back to the CPU for screenshots and tests (`webgpu_read_texture`), pop error scopes (`webgpu_pop_error_scope`) and report the drawing size (`webgpu_window_size` natively, `webgpu_canvas_size` in a browser). The examples are `webgpu-triangle` and `webgpu-raymarch`, which are native only, and `webgpu-compute` and `textured-cube`, which also run in the playground.

## Callbacks

`WaitAnyOnly` callbacks run only in `WaitAny` on their future, and `AllowProcessEvents` ones in `ProcessEvents` or `WaitAny`. `AllowSpontaneous` callbacks may run on any thread natively, but in the browser they run only in `ProcessEvents`, `WaitAny` or `webgpu_present`, so a browser loop that calls none of these never yields to the page. Native callbacks are `#c_call`, so `push_context` before printing. The strings a callback gets live only during the call.

wgpu-native aborts on `wgpuDevicePushErrorScope(device, .Internal)`, so use `.Validation` or `.OutOfMemory` and the uncaptured error callback.

## Native libraries

`jaic -interp` loads the wgpu-native shared library and built programs link the static one. Release archives ship it ([installing](../tools/install.md)); in a checkout run `python3 tools/bindings/fetch_wgpu_native.py`, and from a git worktree point `jaic` at the main checkout's copy:

```sh
JAIC_NATIVE_LIBS=<checkout>/target/native-libs/macos-arm64 jaic examples/webgpu-triangle/main.jai -interp
```

On Windows, wgpu-native needs Microsoft's Visual C++ runtime on the machine that runs the program: install it with `winget install Microsoft.VCRedist.2015+.x64` (or `.arm64`), or put its DLL beside the program.

## In your own page

Create the engine with a WebGPU host, `createEngine(bytes, { host: createWebGPUHost({ canvas, output, onSurface }) })`, run with `playAsync` and forward events with `host.input(event)`. When the page resizes the canvas, `fitCanvas(canvas, event => host.input(event))` from `canvas_input.mjs` keeps `webgpu_canvas_size` up to date. Without a host or `navigator.gpu`, `webgpu_available()` is false.

## Pointer width

A program built with `jacket build --target web` has 4-byte pointers, and one built for `web64` or run in the playground has 8-byte ones. Sizes and counts in the WebGPU structs and calls, such as `wgpuQueueWriteBuffer`, are therefore `Native_Size`, so cast to that and not to `u64`. A page of your own that runs a 32-bit module can pass `createWebGPUHost({ pointerBytes: 4 })`.

## Credits

The bindings come from the `webgpu.h` of [webgpu-headers](https://github.com/webgpu-native/webgpu-headers) (BSD 3-Clause, `LICENSE-webgpu-headers` in `stdlib/Extensions/WebGPU/`). Native calls reach [wgpu-native](https://github.com/gfx-rs/wgpu-native) (MIT OR Apache-2.0), whose licences are in `licenses/wgpu-native/` of every release archive. See [Third-party material](../third-party.md).
