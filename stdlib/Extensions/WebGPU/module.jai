// WebGPU through the standard C API (`webgpu.h`). Natively the calls go to wgpu-native; in the browser
// playground they go to the page's WebGPU. The declarations in `generated.jai` come from the webgpu-headers
// project (BSD 3-Clause, `LICENSE-webgpu-headers` in this folder).
//
// The `wgpu*` procedures and `WGPU*` types are the C API as is. The module adds what that API leaves to
// the platform: `webgpu_request_adapter` and `webgpu_request_device` wait for the asynchronous
// requests, `webgpu_create_surface` makes a surface for a window, `webgpu_surface_format` picks a format
// for it, and `webgpu_present` shows a frame.
//
// ```jai,no_run
// instance := wgpuCreateInstance(null);
// adapter := webgpu_request_adapter(instance);
// device := webgpu_request_device(instance, adapter);
// queue := wgpuDeviceGetQueue(device);
// ```
// @experimental

// test: skip_on(.ANDROID, reason = "WebGPU has no Android window to draw to yet")

#import "Basic";

#if OS != .WASM {
    #import "Window_Type";
}

#load "generated.jai";

// The browser defines these two itself (`wasm.jai`).
#if OS != .WASM {
    #load "generated-native.jai";
}

#if OS == .WASM {
    #load "wasm.jai";
    #load "generated_wasm.jai";
} else #if OS == .MACOS {
    #load "macos.jai";
} else #if OS == .LINUX {
    #load "linux.jai";
} else #if OS == .WINDOWS {
    #load "windows.jai";
}

// wgpu-native, from target/native-libs (see docs/extensions/webgpu.md). Unused in the browser.
libwgpu :: #library "libwgpu_native"; @native(fetched)

// Whether WebGPU can be used here. Natively it is always true, though there may still be no adapter. In the
// browser it is false when the page has no WebGPU or can't suspend the program while it waits, so a program
// can fall back instead of failing at its first call.
//
// ```jai,no_run
// if !webgpu_available() {
//     print("this browser has no WebGPU\n");
//     return;
// }
// ```
webgpu_available :: () -> bool {
    #if OS == .WASM {
        name :: "jai_webgpu_available";
        if !jai_host_provides(name.data, cast(Native_Size) name.count) return false;
        return jai_webgpu_available() != 0;
    } else {
        return true;
    }
}

// The C `size_t`, which is as wide as a pointer: the type of the length of a `WGPUStringView` and of the sizes and
// counts of the C API that are not 64 bits wide on every target.
Native_Size :: type_of(WGPUStringView.length);

// --- Strings ----------------------------------------------------------------------------------

// A `WGPUStringView` for a Jai string, to pass where the C API wants text. It borrows the string's bytes.
//
// ```jai
// view := to_string_view("compute");
// assert(view.length == 7);
// ```
to_string_view :: (s: string) -> WGPUStringView {
    return .{ data = s.data, length = cast(Native_Size) s.count };
}

// A string for a view the implementation wrote (an adapter name, an error message). It borrows the
// view's bytes.
//
// ```jai
// view := to_string_view("hello");
// assert(to_string(view) == "hello");
// ```
to_string :: (view: WGPUStringView) -> string {
    if view.data == null return "";
    if view.length != WGPU_STRLEN return string.{ cast(s64) view.length, view.data };

    count := 0;
    while view.data[count] count += 1;

    return string.{ count, view.data };
}

// --- Waiting ----------------------------------------------------------------------------------

// Processes events until `done` is set by a callback created with mode `.AllowProcessEvents` or
// `.AllowSpontaneous`. Natively it polls wgpu-native and sleeps a little once the wait gets long; in
// the browser each poll lets the page run.
//
// ```jai,no_run
// instance := wgpuCreateInstance(null);
// done := false;
// // ... start something whose callback sets `done` ...
// webgpu_wait(instance, *done);
// ```
webgpu_wait :: (instance: WGPUInstance, done: *bool) {
    polls := 0;

    while !done.* {
        wgpuInstanceProcessEvents(instance);

        #if OS != .WASM {
            polls += 1;
            if !done.* && polls > 100 sleep_milliseconds(1);
        }
    }
}

// --- Frames in flight -------------------------------------------------------------------------

// The frames a program has submitted that the GPU has not finished. A program that draws faster than its
// GPU (a software adapter, a very large window) otherwise queues frames without limit, and the next call
// that waits for the GPU, such as configuring a surface or closing the device, blocks its window for as long as
// the whole queue takes. Keep one where it stays put, as long as the queue lives: callbacks write to it.
//
// ```jai,no_run
// frames: Frame_Queue;
// instance := wgpuCreateInstance(null);
// queue: WGPUQueue; // from the device
//
// webgpu_frames_update(*frames, instance);
// if webgpu_frames_have_room(*frames) {
//     // ... draw and submit a frame ...
//     webgpu_frame_submitted(*frames, queue);
// }
// ```
Frame_Queue :: struct {
    in_flight: s64; // submitted, not yet finished
    limit: s64 = 2; // frames that may be in flight at once
}

// Lets the callbacks of frames the GPU has finished run. Call it once per iteration of the program's loop.
//
// ```jai,no_run
// frames: Frame_Queue;
// instance := wgpuCreateInstance(null);
// webgpu_frames_update(*frames, instance);
// ```
webgpu_frames_update :: (frames: *Frame_Queue, instance: WGPUInstance) {
    #if OS != .WASM wgpuInstanceProcessEvents(instance);
}

// Whether another frame may be submitted: fewer than `limit` are in flight.
//
// ```jai
// frames: Frame_Queue;
// assert(webgpu_frames_have_room(*frames));
//
// frames.in_flight = 2;
// assert(!webgpu_frames_have_room(*frames));
// ```
webgpu_frames_have_room :: (frames: *Frame_Queue) -> bool {
    return frames.in_flight < frames.limit;
}

// Counts a frame as in flight until the GPU finishes the commands submitted so far to `queue`. Call it
// right after the frame's `wgpuQueueSubmit`. The browser paces its own frames, so there it counts nothing.
//
// ```jai,no_run
// frames: Frame_Queue;
// queue: WGPUQueue; // from the device
// // ... wgpuQueueSubmit(queue, 1, *commands) ...
// webgpu_frame_submitted(*frames, queue);
// ```
webgpu_frame_submitted :: (frames: *Frame_Queue, queue: WGPUQueue) {
    #if OS == .WASM return;

    frames.in_flight += 1;

    info: WGPUQueueWorkDoneCallbackInfo;
    info.mode = .AllowProcessEvents;
    info.callback = (status: WGPUQueueWorkDoneStatus, message: WGPUStringView, userdata1: *void, userdata2: *void) #c_call {
        (cast(*Frame_Queue) userdata1).in_flight -= 1;
    };

    info.userdata1 = frames;
    wgpuQueueOnSubmittedWorkDone(queue, info);
}

// Waits until the GPU has finished every frame counted by `webgpu_frame_submitted`. Call it before
// freeing `frames` or closing the device.
//
// ```jai,no_run
// frames: Frame_Queue;
// instance := wgpuCreateInstance(null);
// webgpu_frames_drain(*frames, instance);
// ```
webgpu_frames_drain :: (frames: *Frame_Queue, instance: WGPUInstance) {
    polls := 0;

    while frames.in_flight > 0 {
        webgpu_frames_update(frames, instance);

        #if OS != .WASM {
            polls += 1;
            if frames.in_flight > 0 && polls > 100 sleep_milliseconds(1);
        }
    }
}

// What to do about a window's surface once the window has `width` by `height` pixels and the surface is
// configured for `configured_width` by `configured_height` (zero when it is not).
Surface_Step :: enum u8 {
    NONE; // nothing: the surface already has the size, or the window has none (minimised)
    WAIT; // the size changed, but frames are still in flight: configuring now would block on them
    CONFIGURE; // configure the surface for the window's size
}

// Decides when to configure a surface for a window's new size. `wgpuSurfaceConfigure` waits for the GPU to
// finish the frames in flight, which blocks the window's thread: configure once `in_flight` (a
// `Frame_Queue`'s) is zero, and stop submitting frames in the meantime.
//
// ```jai
// assert(webgpu_surface_step(800, 600, 640, 480, 3) == .WAIT);
// assert(webgpu_surface_step(800, 600, 640, 480, 0) == .CONFIGURE);
// assert(webgpu_surface_step(0, 0, 640, 480, 0) == .NONE); // minimised
// assert(webgpu_surface_step(640, 480, 640, 480, 3) == .NONE);
// ```
webgpu_surface_step :: (width: s64, height: s64, configured_width: s64, configured_height: s64, in_flight: s64) -> Surface_Step {
    if width <= 0 || height <= 0 return .NONE;
    if width == configured_width && height == configured_height return .NONE;

    return ifx in_flight > 0 then .WAIT else .CONFIGURE;
}

#if OS == .LINUX {
    #scope_module
    NO_ADAPTER_HELP :: "\nInstall a Vulkan driver for the GPU (on Debian and Ubuntu, the mesa-vulkan-drivers package); `vulkaninfo` lists what is found.";
    #scope_export
} else {
    #scope_module
    NO_ADAPTER_HELP :: "";
    #scope_export
}

// Requests an adapter (a GPU) and waits for it. Returns null, and logs why, when there is none.
// Pass `WGPURequestAdapterOptions` to select `backendType` (for example `.Vulkan` or `.D3D12`)
// and set `forceFallbackAdapter = 1` for software rendering (lavapipe or WARP). The default
// null options leave selection to WebGPU; unsupported requests return null.
//
// ```jai,no_run
// instance := wgpuCreateInstance(null);
// adapter := webgpu_request_adapter(instance);
// if !adapter return;
// ```
webgpu_request_adapter :: (instance: WGPUInstance, options: *WGPURequestAdapterOptions = null) -> WGPUAdapter {
    state: Request_State;
    info: WGPURequestAdapterCallbackInfo;
    info.mode = .AllowProcessEvents;
    info.callback = (status: WGPURequestAdapterStatus, adapter: WGPUAdapter, message: WGPUStringView, userdata1: *void, userdata2: *void) #c_call {
        state := cast(*Request_State) userdata1;
        state.result = adapter;
        if status != .Success copy_message(*state.message, message);
        state.done = true;
    };

    info.userdata1 = *state;
    wgpuInstanceRequestAdapter(instance, options, info);
    webgpu_wait(instance, *state.done);
    if !state.result log_error("WebGPU: no adapter: %%", message_text(*state.message), NO_ADAPTER_HELP);

    return cast(WGPUAdapter) state.result;
}

// Requests a device from an adapter and waits for it. Returns null on failure. Uncaptured errors are
// logged unless the descriptor sets its own callback.
//
// ```jai,no_run
// instance := wgpuCreateInstance(null);
// adapter := webgpu_request_adapter(instance);
// device := webgpu_request_device(instance, adapter);
// ```
webgpu_request_device :: (instance: WGPUInstance, adapter: WGPUAdapter, descriptor: *WGPUDeviceDescriptor = null) -> WGPUDevice {
    desc: WGPUDeviceDescriptor;
    if descriptor desc = descriptor.*;

    if !desc.uncapturedErrorCallbackInfo.callback {
        desc.uncapturedErrorCallbackInfo.callback = (device: *WGPUDevice, type: WGPUErrorType, message: WGPUStringView, userdata1: *void, userdata2: *void) #c_call {
            push_context,defer_pop webgpu_callback_context;
            log_error("WebGPU % error: %", type, to_string(message));
        };
    }

    state: Request_State;
    info: WGPURequestDeviceCallbackInfo;
    info.mode = .AllowProcessEvents;
    info.callback = (status: WGPURequestDeviceStatus, device: WGPUDevice, message: WGPUStringView, userdata1: *void, userdata2: *void) #c_call {
        state := cast(*Request_State) userdata1;
        state.result = device;
        if status != .Success copy_message(*state.message, message);
        state.done = true;
    };

    info.userdata1 = *state;
    webgpu_callback_context = context;
    webgpu_callback_context.stack_trace = null; // the trace points into this frame, which a later callback outlives
    wgpuAdapterRequestDevice(adapter, *desc, info);
    webgpu_wait(instance, *state.done);
    if !state.result log_error("WebGPU: no device: %", message_text(*state.message));

    return cast(WGPUDevice) state.result;
}

// Maps `size` bytes of `buffer` at `offset` for reading (`.Read`) or writing (`.Write`) and waits until they
// are mapped. `wgpuBufferGetConstMappedRange` or `wgpuBufferGetMappedRange` then give the bytes, and
// `wgpuBufferUnmap` ends the mapping. Returns false, and logs why, when mapping failed.
//
// ```jai,no_run
// instance := wgpuCreateInstance(null);
// buffer: WGPUBuffer;
// if webgpu_map_buffer(instance, buffer, .Read) {
//     bytes := wgpuBufferGetConstMappedRange(buffer, 0, 64);
//     // ... read from bytes ...
//     wgpuBufferUnmap(buffer);
// }
// ```
webgpu_map_buffer :: (instance: WGPUInstance, buffer: WGPUBuffer, mode: WGPUMapMode, offset: u64 = 0, size: u64 = WGPU_WHOLE_SIZE) -> bool {
    state: Map_State;
    info: WGPUBufferMapCallbackInfo;
    info.mode = .AllowProcessEvents;
    info.callback = (status: WGPUMapAsyncStatus, message: WGPUStringView, userdata1: *void, userdata2: *void) #c_call {
        state := cast(*Map_State) userdata1;
        state.status = status;
        copy_message(*state.message, message);
        state.done = true;
    };

    info.userdata1 = *state;
    // wgpu-native rejects WGPU_WHOLE_MAP_SIZE ("must be multiple of 4"): pass the rest's size.
    if size == WGPU_WHOLE_SIZE || size == WGPU_WHOLE_MAP_SIZE size = wgpuBufferGetSize(buffer) - offset;

    wgpuBufferMapAsync(buffer, mode, cast(Native_Size) offset, cast(Native_Size) size, info);
    webgpu_wait(instance, *state.done);

    if state.status != .Success {
        log_error("WebGPU: mapping a buffer failed (%): %", state.status, message_text(*state.message));
        return false;
    }

    return true;
}

// Copies the base level of a 2D texture back to the CPU and returns its bytes, rows packed one after
// another. The texture needs the `.CopySrc` usage and can't be multisampled. Free the result with
// `array_free`. It submits its own command buffer and waits, so use it for screenshots and tests rather
// than every frame. Returns an empty array, and logs why, on failure.
//
// ```jai,no_run
// instance := wgpuCreateInstance(null);
// device: WGPUDevice;
// queue: WGPUQueue;
// texture: WGPUTexture;
// pixels := webgpu_read_texture(instance, device, queue, texture, 256, 256);
// defer array_free(pixels);
// ```
webgpu_read_texture :: (instance: WGPUInstance, device: WGPUDevice, queue: WGPUQueue, texture: WGPUTexture, width: s32, height: s32, bytes_per_pixel := 4) -> [] u8 {
    if width <= 0 || height <= 0 || bytes_per_pixel <= 0 {
        log_error("WebGPU: cannot read a % x % texture of % bytes per pixel", width, height, bytes_per_pixel);
        return .[];
    }

    packed_row := width * bytes_per_pixel;
    padded_row := (packed_row + 255) / 256 * 256;
    size := cast(u64) padded_row * cast(u64) height;

    buffer_desc: WGPUBufferDescriptor;
    buffer_desc.size = size;
    buffer_desc.usage = .MapRead | .CopyDst;
    readback := wgpuDeviceCreateBuffer(device, *buffer_desc);

    defer wgpuBufferRelease(readback);

    source: WGPUTexelCopyTextureInfo;
    source.texture = texture;
    source.aspect = .All;
    destination: WGPUTexelCopyBufferInfo;
    destination.buffer = readback;
    destination.layout.bytesPerRow = cast(u32) padded_row;
    destination.layout.rowsPerImage = cast(u32) height;
    extent := WGPUExtent3D.{ cast(u32) width, cast(u32) height, 1 };

    encoder := wgpuDeviceCreateCommandEncoder(device, null);

    wgpuCommandEncoderCopyTextureToBuffer(encoder, *source, *destination, *extent);
    commands := wgpuCommandEncoderFinish(encoder, null);

    wgpuQueueSubmit(queue, 1, *commands);
    wgpuCommandBufferRelease(commands);
    wgpuCommandEncoderRelease(encoder);

    if !webgpu_map_buffer(instance, readback, .Read, 0, size) return .[];

    mapped := cast(*u8) wgpuBufferGetConstMappedRange(readback, 0, cast(Native_Size) size);

    pixels: [] u8;

    if mapped {
        array_resize(*pixels, packed_row * height, initialize = false);

        for y: 0..height - 1 {
            memcpy(pixels.data + y * packed_row, mapped + y * padded_row, packed_row);
        }
    } else {
        log_error("WebGPU: the mapped range of the readback buffer is null");
    }

    wgpuBufferUnmap(readback);

    return pixels;
}

// Pops the device's innermost error scope and waits for it. Returns the type of the first error the scope
// caught (`.NoError` for none) and its message, which lives in temporary storage.
//
// ```jai,no_run
// instance := wgpuCreateInstance(null);
// device: WGPUDevice;
// wgpuDevicePushErrorScope(device, .Validation);
// // ... calls that might be invalid ...
// type, message := webgpu_pop_error_scope(instance, device);
// if type != .NoError print("%\n", message);
// ```
webgpu_pop_error_scope :: (instance: WGPUInstance, device: WGPUDevice) -> WGPUErrorType, message: string {
    state: Error_Scope_State;
    info: WGPUPopErrorScopeCallbackInfo;
    info.mode = .AllowProcessEvents;
    info.callback = (status: WGPUPopErrorScopeStatus, type: WGPUErrorType, message: WGPUStringView, userdata1: *void, userdata2: *void) #c_call {
        state := cast(*Error_Scope_State) userdata1;
        state.type = ifx status == .Success then type else .Unknown;
        copy_message(*state.message, message);
        state.done = true;
    };

    info.userdata1 = *state;
    wgpuDevicePopErrorScope(device, info);
    webgpu_wait(instance, *state.done);

    return state.type, copy_temporary_string(message_text(*state.message));
}

// --- Surfaces and frames ------------------------------------------------------------------------

// Native-only helper for a Window_Creation window. A browser embedding supplies
// its canvas to the C API's wgpuInstanceCreateSurface instead. Null without a window:
// wgpu-native aborts the process on most calls given a null surface, so check before using it.
#if OS != .WASM {
    // Makes a surface for a `Window_Creation` window. It's native only; in the browser, pass the canvas to
    // `wgpuInstanceCreateSurface`. Returns null, and logs why, when the window is invalid.
    //
    // ```jai,no_run,skip_on(wasm)
    // #import "Window_Creation";
    //
    // instance := wgpuCreateInstance(null);
    // window := create_window(800, 600, "gpu");
    // surface := webgpu_create_surface(instance, window);
    // ```
    webgpu_create_surface :: (instance: WGPUInstance, window: Window_Type) -> WGPUSurface {
        #if OS != .WASM {
            if !window {
                log_error("WebGPU: no window to make a surface for (create one with Window_Creation's create_window)");
                return null;
            }
        }

        desc: WGPUSurfaceDescriptor;

        #if OS == .MACOS {
            source: WGPUSurfaceSourceMetalLayer;
            source.layer = webgpu_metal_layer(window);
            if !source.layer return null;
            desc.nextInChain = *source.chain;
        } else #if OS == .WINDOWS {
            source: WGPUSurfaceSourceWindowsHWND;
            source.hinstance = webgpu_module_instance();
            source.hwnd = window;
            desc.nextInChain = *source.chain;
        } else #if OS == .LINUX {
            source: WGPUSurfaceSourceXlibWindow;
            source.display = webgpu_x11_display();
            if !source.display return null;

            source.window = cast(u64) window;
            desc.nextInChain = *source.chain;
        }

        return wgpuInstanceCreateSurface(instance, *desc);
    }
}

// The format to configure `surface` with: one it supports that is not sRGB, unless `srgb` is set, so colours
// mean the same everywhere. Natively a surface usually lists an sRGB format first, where the GPU converts the
// shader's output on write; a browser canvas has only plain formats. A shader that writes already encoded colours
// wants `srgb = false`; one that writes linear colours wants `srgb = true` and must encode them itself where
// the surface has no sRGB format (see `webgpu_format_is_srgb`). Returns `.Undefined` when the surface lists none.
//
// ```jai,no_run
// surface: WGPUSurface;
// adapter: WGPUAdapter;
// format := webgpu_surface_format(surface, adapter);
// ```
webgpu_surface_format :: (surface: WGPUSurface, adapter: WGPUAdapter, srgb := false) -> WGPUTextureFormat {
    if !surface || !adapter return .Undefined;

    caps: WGPUSurfaceCapabilities;
    if wgpuSurfaceGetCapabilities(surface, adapter, *caps) != .Success || caps.formatCount == 0 return .Undefined;

    defer wgpuSurfaceCapabilitiesFreeMembers(caps);

    for 0..cast(s64) caps.formatCount - 1 {
        format := caps.formats[it];
        if webgpu_format_is_srgb(format) == srgb return format;
    }

    // None of the wanted kind: the surface's preferred one.
    return caps.formats[0];
}

// How to present to `surface`: `.Fifo` waits for the display (vsync, which every surface has); without
// `vsync` it is `.Mailbox`, which shows the newest frame at the next refresh without tearing, or
// `.Immediate` where that is missing, and `.Fifo` when the surface offers neither.
//
// ```jai,no_run
// surface: WGPUSurface;
// adapter: WGPUAdapter;
// mode := webgpu_present_mode(surface, adapter, vsync = false);
// ```
webgpu_present_mode :: (surface: WGPUSurface, adapter: WGPUAdapter, vsync: bool) -> WGPUPresentMode {
    if vsync || !surface || !adapter return .Fifo;

    caps: WGPUSurfaceCapabilities;
    if wgpuSurfaceGetCapabilities(surface, adapter, *caps) != .Success return .Fifo;

    defer wgpuSurfaceCapabilitiesFreeMembers(caps);

    mailbox, immediate := false;

    for 0..cast(s64) caps.presentModeCount - 1 {
        if caps.presentModes[it] == .Mailbox mailbox = true;
        if caps.presentModes[it] == .Immediate immediate = true;
    }

    if mailbox return .Mailbox;
    if immediate return .Immediate;

    return .Fifo;
}

// Whether the GPU sRGB-encodes writes to `format`.
//
// ```jai
// assert(webgpu_format_is_srgb(.BGRA8UnormSrgb));
// assert(!webgpu_format_is_srgb(.BGRA8Unorm));
// ```
webgpu_format_is_srgb :: (format: WGPUTextureFormat) -> bool {
    if format == {
        case .RGBA8UnormSrgb; #through;
        case .BGRA8UnormSrgb; #through;
        case .BC1RGBAUnormSrgb; #through;
        case .BC2RGBAUnormSrgb; #through;
        case .BC3RGBAUnormSrgb; #through;
        case .BC7RGBAUnormSrgb; #through;
        case .ETC2RGB8UnormSrgb; #through;
        case .ETC2RGB8A1UnormSrgb; #through;
        case .ETC2RGBA8UnormSrgb;
            return true;
        case; // Other members deliberately do nothing.
    }

    // The ASTC sRGB formats are the odd values from ASTC4x4UnormSrgb on.
    if format >= .ASTC4x4UnormSrgb && format <= .ASTC12x12UnormSrgb return (cast(u32) format - cast(u32) WGPUTextureFormat.ASTC4x4UnormSrgb) % 2 == 0;

    return false;
}

#if OS == .WASM {
    // Browser only: the size in pixels of the page's canvas. It changes when the page resizes the canvas, so
    // compare it each frame and configure the surface again.
    //
    // ```jai,no_run,only(wasm)
    // width, height := webgpu_canvas_size();
    // ```
    webgpu_canvas_size :: () -> width: s32, height: s32 {
        w, h: u32;
        jai_canvas_size(*w, *h);
        return cast(s32) w, cast(s32) h;
    }
} else {
    // Native only: the size in pixels of the surface `window` shows.
    //
    // ```jai,no_run,skip_on(wasm)
    // #import "Window_Creation";
    //
    // window: Window_Type;
    // width, height := webgpu_window_size(window);
    // ```
    webgpu_window_size :: (window: Window_Type) -> width: s32, height: s32 {
        #if OS == .MACOS {
            return webgpu_macos_drawable_size(window);
        } else #if OS == .ANDROID {
            A :: #import "Android";
            if !window return 0, 0;

            return A.ANativeWindow_getWidth(window), A.ANativeWindow_getHeight(window);
        } else {
            WC :: #import "Window_Creation";
            _, _, w, h, ok := WC.get_dimensions(window, false);
            if !ok return 0, 0;

            return cast(s32) w, cast(s32) h;
        }
    }
}

// wgpu-native's own wgpuSurfaceGetCurrentTexture status (wgpu.h, not webgpu.h): the window is not
// visible, so there is no texture this frame. Only its Metal backend reports it, instead of
// blocking for up to a second; skip the frame (handle events, wait a little) and try again.
WEBGPU_SURFACE_OCCLUDED :: cast(WGPUSurfaceGetCurrentTextureStatus) 0x0003_0001;

// Shows the frame drawn into the surface's current texture and waits until the next one is due. Natively
// that is `wgpuSurfacePresent`, which blocks for vsync on a FIFO surface. In the browser it waits for the
// page's next animation frame.
//
// ```jai,no_run
// surface: WGPUSurface;
// while true {
//     // ... draw into the surface's current texture ...
//     webgpu_present(surface);
// }
// ```
webgpu_present :: (surface: WGPUSurface) {
    #if OS == .WASM {
        webgpu_wasm_next_frame();
    } else {
        wgpuSurfacePresent(surface);
    }
}

#scope_module

Request_State :: struct {
    done: bool;
    result: *void;
    message: Message_Copy;
}

// A callback's message lives only during the callback: callbacks copy it here.
Message_Copy :: struct {
    bytes: [512] u8;
    count: s64;
}

copy_message :: (copy: *Message_Copy, message: WGPUStringView) #c_call {
    text := to_string_c(message);
    copy.count = text.count;
    if copy.count > copy.bytes.count copy.count = copy.bytes.count;
    if copy.count memcpy(copy.bytes.data, text.data, copy.count);
}

message_text :: (copy: *Message_Copy) -> string {
    return string.{ copy.count, copy.bytes.data };
}

// to_string, callable from a #c_call callback.
to_string_c :: (view: WGPUStringView) -> string #c_call {
    if view.data == null return "";
    if view.length != WGPU_STRLEN return string.{ cast(s64) view.length, view.data };

    count := 0;
    while view.data[count] count += 1;

    return string.{ count, view.data };
}

Map_State :: struct {
    done: bool;
    status: WGPUMapAsyncStatus;
    message: Message_Copy;
}

Error_Scope_State :: struct {
    done: bool;
    type: WGPUErrorType;
    message: Message_Copy;
}

webgpu_callback_context: #Context;
