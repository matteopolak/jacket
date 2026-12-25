// The WebGPU objects that an app and its UI share: one instance, adapter, device and queue.
//
// A game engine draws into textures of its own and the UI shows them, so both must use the same
// device: a texture made on one device cannot be sampled on another. Make a `Gpu` first, hand it to
// the engine, and give it to `run_app` (through `App_Options.gpu`) or to the renderers. Every
// window's renderer then borrows it.

// An instance, adapter, device and queue. Make one with `create_gpu` and release it with `close`
// after every renderer that borrows it.
//
// ```jai,no_run
// gpu := create_gpu();
// defer close(gpu);
// assert(gpu.device != null);
// ```
Gpu :: struct {
    instance: WGPUInstance;
    adapter: WGPUAdapter;
    device: WGPUDevice;
    queue: WGPUQueue;

    // The format windows on this GPU draw in (what their surfaces prefer), or `.RGBA8Unorm` when it
    // was made without a window. An engine that renders to a texture the UI shows may use any
    // format a shader can sample; this one is a good default.
    format: WGPUTextureFormat = .RGBA8Unorm;
}

// Make the GPU objects. Returns null, after logging why, when there is no adapter or device.
//
// - window: a window the GPU must be able to draw into. Pass it when the app will present to a
//   window; the adapter is then chosen to work with that window and `format` is the window's.
//   Leave it out for offscreen use.
// - adapter_options: optional adapter selection, such as forcing software rendering. Null takes the default.
//
// ```jai,no_run,skip_on(android, ios)
// #import "Window_Creation";
//
// window := create_window(800, 600, "engine");
// gpu := create_gpu(window);
// defer close(gpu);
// renderer := create_window_renderer(window, 800, 600, gpu);
// defer close(renderer);
// ```
create_gpu :: (window: Window_Type = WT.INVALID_WINDOW, adapter_options: *WGPURequestAdapterOptions = null) -> *Gpu {
    gpu := New(Gpu);
    gpu.instance = wgpuCreateInstance(null);

    if !gpu.instance {
        close(gpu);
        return null;
    }

    options: WGPURequestAdapterOptions;
    surface: WGPUSurface;

    if adapter_options options = adapter_options.*;

    // The adapter has to be chosen with the surface it will present to, so make a probe surface.
    if window != WT.INVALID_WINDOW {
        surface = webgpu_create_surface(gpu.instance, window);

        if !surface {
            close(gpu);
            return null;
        }

        options.compatibleSurface = surface;
    }

    gpu.adapter = webgpu_request_adapter(gpu.instance, *options);

    if gpu.adapter {
        gpu.device = webgpu_request_device(gpu.instance, gpu.adapter);
    }

    if gpu.device {
        gpu.queue = wgpuDeviceGetQueue(gpu.device);
        if surface gpu.format = webgpu_surface_format(surface, gpu.adapter);
    }

    if surface wgpuSurfaceRelease(surface);

    if !gpu.queue {
        close(gpu);
        return null;
    }

    return gpu;
}

// Release the GPU objects. Close every renderer that borrows it, and stop using textures made
// on its device, first.
//
// - gpu: the GPU to release. Null does nothing.
//
// ```jai,no_run
// gpu := create_gpu();
// close(gpu);
// ```
close :: (gpu: *Gpu) {
    if !gpu return;

    if gpu.queue wgpuQueueRelease(gpu.queue);
    if gpu.device wgpuDeviceRelease(gpu.device);
    if gpu.adapter wgpuAdapterRelease(gpu.adapter);
    if gpu.instance wgpuInstanceRelease(gpu.instance);

    free(gpu);
}
