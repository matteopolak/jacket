// The platform layer: a window (natively) or the page's canvas (in the browser), its WebGPU
// surface, input from the window system or the canvas, and the renderer drawing into the surface
// every frame. `run_game` opens it when `window` is set; tests and dedicated servers run without
// it.

// What the platform service holds while the game has a window.
Platform :: struct {
    window: Window_Type; // natively; the browser has its one canvas
    gpu: Gpu_Device;
    surface: WGPUSurface;
    format: WGPUTextureFormat;
    width: s32; // the window's size now
    height: s32;
    configured_width: s32; // the size the surface is configured for (zero before the first time)
    configured_height: s32;
    configured: bool; // the surface has the window's size, so frames can be drawn
    frames: Frame_Queue; // submitted and not yet finished by the GPU
    gpu_busy: bool; // the last frame was held back for the GPU
    renderer: *Renderer;
    last_time: float64;
    frames_skipped: s64; // frames with no surface texture (minimised, occluded)
    next_frame: float64; // when the next frame may start, by `frame_budget`
}

PLATFORM_SERVICE :: "platform";

// The game's platform, or null when it runs without a window.
platform_of :: (game: *Game) -> *Platform {
    return cast(*Platform) find_service(game, PLATFORM_SERVICE);
}

// The renderer that draws the game's window, or null without one.
renderer_of :: (game: *Game) -> *Renderer {
    platform := platform_of(game);
    return ifx platform then platform.renderer else null;
}

// Turns waiting for the display on or off while the game runs. With it on, frames come no faster
// than the display refreshes; off, as fast as the game makes them (see `Game_Options.max_fps`).
set_vsync :: (game: *Game, on: bool) {
    game.options.vsync = on;

    platform := platform_of(game);
    if !platform || !platform.configured return;

    // The present mode is part of the surface's configuration: configure it again, once no frame waits.
    platform.configured_width = 0;
    platform.configured_height = 0;
    resize(game, platform, platform.width, platform.height);
}

// Plays a game's sound through the system's default output device, window or not (a game with a window
// does so already). Returns false, with the game left silent and a warning logged, when there is no
// device. Replaces a sink from `attach_audio_sink`.
//
//     if !attach_audio_device(game) log("playing silently");
attach_audio_device :: (game: *Game) -> bool {
    install_audio_driver();

    system := cast(*Audio_System) find_service(game, "audio");
    if !system system = enable_audio(game);
    if system.device return true;

    close_output(system);
    open_audio_device(system);

    return system.device != null;
}

// The engine's key for a window-system key code: the same numbering up to the mouse buttons. `NONE` when the engine
// has no such key.
engine_key :: (code: IN.Key_Code) -> Key {
    if code == .SPACEBAR return .SPACE;
    if code == .ARROW_UP return .UP;
    if code == .ARROW_DOWN return .DOWN;
    if code == .ARROW_LEFT return .LEFT;
    if code == .ARROW_RIGHT return .RIGHT;
    if code == .CMD return .SUPER;

    value := cast(u32) code;
    // The engine's numbers from here on are its controller buttons.
    if value >= cast(u32) Key.PAD_A return .NONE;

    // Lower-case letters come as their upper-case keys.
    if value >= #char "a" && value <= #char "z" value -= 32;

    return cast(Key) value;
}

#scope_module

IN :: #import "Input";
#import "Window_Type";

WC :: #import "Window_Creation";

#if OS != .WASM {
    Desktop :: #import "Extensions/Desktop";
}

// Sound comes from Extensions/Audio: WebAudio in the browser, the system's audio natively.
Audio_Dev :: #import "Extensions/Audio";

// Opens the window, the GPU and the renderer, and adds the system that draws each frame.
open_platform :: (game: *Game) -> bool {
    platform := New(Platform);
    o := game.options;
    instance: WGPUInstance;

    #if OS == .WASM {
        if !webgpu_available() {
            log("platform: this page has no WebGPU", level = .ERROR);
            Basic.free(platform);
            return false;
        }

        // The page binds a surface made with no window to its canvas.
        instance = wgpuCreateInstance(null);
        surface_desc: WGPUSurfaceDescriptor;

        platform.surface = wgpuInstanceCreateSurface(instance, *surface_desc);
    } else {
        wide, high := Desktop.fit_window_size(o.width, o.height);

        platform.window = WC.create_window(wide, high, o.title);
        if !platform.window {
            log("platform: could not open a window", level = .ERROR);
            Basic.free(platform);
            return false;
        }

        // The adapter must be able to present to the window, so ask with its surface.
        instance = wgpuCreateInstance(null);
        platform.surface = webgpu_create_surface(instance, platform.window);
    }

    if !open_gpu(platform, instance) {
        log("platform: no GPU can draw to the window", level = .ERROR);
        close_platform(game, platform);
        return false;
    }

    platform.format = webgpu_surface_format(platform.surface, platform.gpu.adapter);
    platform.renderer = create_renderer(*platform.gpu, platform.format);
    platform.last_time = seconds_since_init();

    width, height := surface_size(platform);

    resize(game, platform, width, height);

    install_audio_driver();

    add_service(game, PLATFORM_SERVICE, platform, close_platform);
    add_system(game, "present", .RENDER, present_frame, order = 1000);

    return true;
}

// Pumps window events into the game's input and returns the seconds since the last frame.
platform_frame :: (game: *Game) -> float {
    platform := platform_of(game);

    if !platform {
        poll_gamepad(game);

        return game.time.fixed_dt;
    }

    IN.update_window_events();
    input := *game.input;

    for IN.events_this_frame {
        if it.type == {
            case .QUIT;
                game.quit = true;

            case .KEYBOARD;
                key := engine_key(it.key_code);
                if key != .NONE && !it.repeat key_event(input, key, it.key_pressed != 0);

            case .TEXT_INPUT;
                text_input(input, it.utf32);

            case .MOUSE_WHEEL;
                if it.typical_wheel_delta != 0 mouse_wheel(input, cast(float) it.wheel_delta / it.typical_wheel_delta);

            case .WINDOW;
                if it.window_event_type == .LOST_FOCUS {
                    input.has_focus = false;
                    release_all(input);
                } else if it.window_event_type == .GAINED_FOCUS {
                    input.has_focus = true;
                }

            case; // Drops and touches are not game input yet.
        }
    }

    #if OS == .WASM {
        // Read the canvas size every frame.
        width, height := surface_size(platform);
        if width != platform.width || height != platform.height resize(game, platform, width, height);

    } else {
        for IN.get_window_resizes() if it.window == platform.window resize(game, platform, it.width, it.height);

    }

    // After the window's events, which say whether the game has focus.
    poll_gamepad(game);

    x, y, ok := WC.get_mouse_pointer_position(platform.window, false);
    if ok mouse_move(input, cast(float) x, cast(float) y);

    now := seconds_since_init();
    dt := cast(float) (now - platform.last_time);

    platform.last_time = now;

    if game.options.frame_dt > 0 return game.options.frame_dt;

    // A debugger pause or a dragged window must not ask for seconds of catch-up.
    return min(dt, 0.25);
}

// Sleeps until the next frame is due by `frame_budget`. Natively only: the browser paces its pages.
wait_for_next_frame :: (game: *Game) {
    #if OS == .WASM return;

    platform := platform_of(game);
    if !platform return;

    // A minimised window has no size; one waiting for the GPU is not hidden.
    budget := frame_budget(game.options, game.input.has_focus, platform.width > 0 && platform.height > 0);
    now := seconds_since_init();

    // Frames are held back while the GPU is behind: look for its progress again soon, without spinning.
    if platform.gpu_busy sleep_milliseconds(1);

    if budget <= 0 {
        platform.next_frame = now;
        return;
    }

    // Deadlines step by the budget, so the rate holds on average; a late frame starts the count again.
    platform.next_frame += budget;
    if platform.next_frame < now - budget platform.next_frame = now;

    wait := platform.next_frame - now;
    if wait > 0.001 sleep_milliseconds(cast(s32) (wait * 1000));
}

#scope_file

// Gives `audio_device_driver` the platform's output device, unless a game installed its own.
install_audio_driver :: () {
    if audio_device_driver.open return;

    audio_device_driver = .{ open = open_platform_audio, close = close_platform_audio };
}

// The driver's open: the default device at the mixer's rate, or null when there is none (on a page
// that has not provided the audio host, or a machine without a sound device).
open_platform_audio :: (rate: s32, channels: s32, producer: Audio_Out.Audio_Producer) -> (device: *void, output: *Audio_Output) {
    device := New(Audio_Dev.Audio_Device);

    if !Audio_Dev.open_device(device, rate, channels, producer) {
        log("audio: %", device.error, level = .WARNING);
        Basic.free(device);
        return null, null;
    }

    return device, *device.output;
}

close_platform_audio :: (device: *void) {
    audio := cast(*Audio_Dev.Audio_Device) device;

    Audio_Dev.close_device(audio);
    Basic.free(audio);
}

// The surface's size in pixels: the window's, or the canvas's.
surface_size :: (platform: *Platform) -> width: s32, height: s32 {
    #if OS == .WASM return webgpu_canvas_size();
    else return webgpu_window_size(platform.window);
}

open_gpu :: (platform: *Platform, instance: WGPUInstance) -> bool {
    if !platform.surface {
        if instance wgpuInstanceRelease(instance);
        return false;
    }

    options: WGPURequestAdapterOptions;
    options.compatibleSurface = platform.surface;
    options.powerPreference = .HighPerformance;

    return create_device(*platform.gpu, *options, instance);
}

// Takes the window's new size, in pixels. The surface follows it as soon as no frame is in flight (see
// `sync_surface`). A zero size (minimised) stops the frames.
resize :: (game: *Game, platform: *Platform, width: s32, height: s32) {
    platform.width = width;
    platform.height = height;
    sync_surface(game, platform);
}

// Configures the surface for the window's size once the GPU has finished the frames in flight: configuring
// waits for them, and a software GPU that is a minute of frames behind would keep the window from answering
// for that long. Until then no frame is drawn, so the queue empties.
sync_surface :: (game: *Game, platform: *Platform) {
    step := webgpu_surface_step(platform.width, platform.height, platform.configured_width, platform.configured_height, platform.frames.in_flight);

    if step == .CONFIGURE {
        config: WGPUSurfaceConfiguration;
        config.device = platform.gpu.device;
        config.format = platform.format;
        config.usage = .RenderAttachment;
        config.width = cast(u32) platform.width;
        config.height = cast(u32) platform.height;
        config.alphaMode = .Auto;
        config.presentMode = webgpu_present_mode(platform.surface, platform.gpu.adapter, game.options.vsync);
        wgpuSurfaceConfigure(platform.surface, *config);

        platform.configured_width = platform.width;
        platform.configured_height = platform.height;
        game.view_size = .{ cast(float) platform.width, cast(float) platform.height };
    }

    platform.configured = platform.width > 0 && platform.height > 0 && platform.width == platform.configured_width && platform.height == platform.configured_height;
}

// The RENDER system: draws the scene into the surface's texture and shows it.
present_frame :: (game: *Game) {
    platform := platform_of(game);
    if !platform return;

    webgpu_frames_update(*platform.frames, platform.gpu.instance);
    sync_surface(game, platform);

    // Nothing is drawn while the window is minimised, while the surface waits for the GPU, or while the GPU
    // is behind.
    platform.gpu_busy = platform.width > 0 && platform.height > 0 && (!platform.configured || !webgpu_frames_have_room(*platform.frames));

    if !platform.configured || platform.gpu_busy {
        platform.frames_skipped += 1;
        return;
    }

    current: WGPUSurfaceTexture;

    wgpuSurfaceGetCurrentTexture(platform.surface, *current);

    if current.status != .SuccessOptimal && current.status != .SuccessSuboptimal {
        if current.texture wgpuTextureRelease(current.texture);

        platform.frames_skipped += 1;

        // A lost or outdated surface comes back after configuring it again.
        if current.status == .Outdated || current.status == .Lost {
            platform.configured_width = 0;
            platform.configured_height = 0;
            sync_surface(game, platform);
        }

        return;
    }

    target: Gpu_Texture;
    target.texture = current.texture;
    target.view = wgpuTextureCreateView(current.texture, null);
    target.width = platform.width;
    target.height = platform.height;
    target.format = platform.format;

    render(platform.renderer, game, target);
    webgpu_frame_submitted(*platform.frames, platform.gpu.queue);

    webgpu_present(platform.surface);
    wgpuTextureViewRelease(target.view);
    wgpuTextureRelease(current.texture);
}

close_platform :: (game: *Game, data: *void) {
    platform := cast(*Platform) data;

    // The GPU's callbacks write to `platform`: let it finish before the platform goes.
    webgpu_frames_drain(*platform.frames, platform.gpu.instance);

    if platform.renderer destroy_renderer(platform.renderer);
    if platform.configured_width > 0 wgpuSurfaceUnconfigure(platform.surface);
    if platform.surface wgpuSurfaceRelease(platform.surface);

    close(*platform.gpu);
    #if OS != .WASM if platform.window Desktop.close_window(platform.window);
    Basic.free(platform);
}
