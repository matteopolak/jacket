// The application loop: a native window, the platform's input translated into UI events, a frame
// whenever something needs one, and the GPU renderer. Idle means no frames and a sleeping thread.

// Options for `run_app`.
//
// ```jai,no_run
// options := App_Options.{ title = "Notes", width = 900, height = 600 };
// ```
App_Options :: struct {
    title: string = "Jacket";
    width: int = 960; // logical size in points
    height: int = 640;
    theme: Theme_Mode;
    fonts: bool = true; // load the platform's fonts; run_app returns false, naming JAI_UI_FONT, when none can be found
    menus: [] Menu_Item; // borrowed until the app loop returns; native clicks send matching keys
    frame_limit: int; // stop after this many frames (0: run until the window closes); for smoke tests
    vsync := true; // wait for the display before showing a frame; change it later with `set_vsync`
    title_bar := Title_Bar.SYSTEM; // INTEGRATED draws the title bar in the UI: lay out the top row with `ui.title_insets`, `title_leading_inset`, `title_drag_area` and `window_controls`
    gpu: *Gpu; // the GPU the app shares with the UI, such as an engine's device; null makes one for the run
}

// Open a window, run `build` once and run frames until the window closes. A frame runs only when
// there is work: input, a stale effect, a node to lay out or paint, or a due timer. Returns false
// when the window or the GPU could not be set up.
//
// - options: window title, size, theme, fonts and an optional frame limit.
// - app: your app state, passed to `build`. It must outlive the call.
// - build: declares the widgets and the signals they read.
// - custom_ui: a UI the caller owns, to set the theme or hooks first or to inspect it after. It is
//   not freed on return. When null, `run_app` makes one and releases it.
//
// ```jai,no_run
// #import "Basic";
// #import "Extensions/UI";
//
// Counter :: struct {
//     count: *Signal(int);
// }
//
// main :: () {
//     app: Counter;
//     run_app(.{ title = "Counter", width = 320, height = 200 }, *app, build);
// }
//
// build :: (app: *Counter) {
//     app.count = signal(0);
//     for column(.{ gap = 8, padding = 16 }) {
//         label(app, (app: *Counter) -> string {
//             return tprint("Clicked % times", get(app.count));
//         });
//         button("Click me", .{ on_click = handler(app, (app: *Counter) {
//             set(app.count, peek(app.count) + 1);
//         }) });
//     }
// }
// ```
//
// With a UI of your own:
//
// ```jai,no_run
// main :: () {
//     ui := headless();
//     app: int;
//     run_app(.{ title = "Custom UI" }, *app, (n: *int) {
//         label("hi");
//     }, *ui);
// }
// ```
run_app :: (options: App_Options, app: *$T, build: (app: *T), custom_ui: *UI_State = null) -> bool {
    ui := custom_ui;
    owned := ui == null;

    if owned ui = New(UI_State);

    defer if owned release(ui);

    window := create_window(options.width, options.height, options.title);
    if !window return false;

    defer detach_text_input(window);
    ui.native_window = window;

    if options.title_bar == .INTEGRATED {
        integrated_ui = ui;
        ui.title_insets = set_integrated_title_bar(window, platform_window_hit);
    }

    defer integrated_ui = null;
    defer ui.native_window = NO_WINDOW;
    menu := create_native_menu(window, options.menus, options.title);

    defer destroy_native_menu(menu);

    set_theme(ui, default_theme(options.theme));

    ui.system_fonts = options.fonts;

    if options.fonts {
        error := load_system_fonts(*ui.text);

        if error != "" {
            print("%\n", error);
            return false;
        }
    } else {
        add_synthetic_font(*ui.text);
    }

    clipboard_window = window;
    ui.hooks.clipboard_get = platform_clipboard_get;
    ui.hooks.clipboard_set = platform_clipboard_set;
    ui.hooks.set_cursor = platform_set_cursor;
    ui.hooks.window_action = window_action;
    ui.hooks.create_window = platform_create_window;
    ui.hooks.close_renderer = (renderer: *Renderer) {
        close(renderer);
    };
    ui.hooks.set_renderer_vsync = (renderer: *Renderer, on: bool) {
        set_vsync(renderer, on);
    };

    point_w, point_h := window_points(window);
    pixel_w, pixel_h := webgpu_window_size(window);
    scale := ifx point_w > 0 then cast(float) pixel_w / point_w else 1.0;

    set_scale(*ui.text, scale * ui.zoom);
    ui.size = .{ cast(float) point_w / ui.zoom, cast(float) point_h / ui.zoom };
    mount(ui, app, build);

    gpu := options.gpu;

    if !gpu {
        gpu = create_gpu(window);

        if !gpu {
            print("UI: no GPU or surface is available for the window\n");
            return false;
        }
    }

    defer if !options.gpu close(gpu);

    ui.vsync = options.vsync;
    renderer := create_window_renderer(window, pixel_w, pixel_h, gpu, ui.vsync);

    if !renderer {
        print("UI: no GPU or surface is available for the window\n");
        return false;
    }

    ui.gpu = gpu;
    ui.live = true;
    ensure_first_window(ui);

    first := ui.windows[0];

    first.native = window;
    first.renderer = renderer;
    first.scale = scale;

    // The renderers go before the GPU they borrow, the extra windows before the first one.
    defer {
        ui.live = false;
        ui.gpu = null;
        first.renderer = null;
    }

    defer close(renderer);
    defer release_other_windows(ui);

    watch_pixel_scale(window);
    first.pointer_events = watch_pointer(window);
    refresh_geometry(first);

    frames := 0;

    first.must_draw = true;

    push_ui(ui);
    defer pop_ui();

    while !ui.quit {
        update_events();
        now := seconds_since_init();

        for win: ui.windows win.ui.now = now;

        while true {
            action := poll_native_menu(menu);
            if !action break;

            send_menu_action(ui, options.menus, action);
        }

        // A window that moved or changed size may also have a new monitor and so a new scale.
        for get_window_resizes() sync_native_window(ui, it.window);

        for get_window_moves() {
            refresh_geometry(window_for_native(ui, it.window));
            sync_native_window(ui, it.window);
        }

        for scale_events sync_native_window(ui, it.window);

        if options.title_bar == .INTEGRATED set_title_insets(ui, get_title_insets(window));

        poll_pointers(ui);

        composition_index := 0;

        for index: 0..events_this_frame.count {
            while composition_index < composition_events.count && composition_events[composition_index].position == index {
                event := composition_events[composition_index];
                target := window_for_native(ui, event.window);
                if target send_composition(target.ui, event.text, event.commit, event.cancel, event.cursor);
                composition_index += 1;
            }

            if index < events_this_frame.count route_event(ui, events_this_frame[index]);
        }

        work := false;

        for win: ui.windows {
            if !win.closing && (win.must_draw || needs_frame(win.ui)) work = true;
        }

        if !work {
            reap_windows(ui);

            // Sleep until an event, the next timer or the next look at the pointer.
            wait_for_events(idle_wait_seconds(ui, seconds_since_init()));
            continue;
        }

        reset_temporary_storage();

        index := 0;

        while index < ui.windows.count {
            win := ui.windows[index];

            index += 1;

            if win.closing || !win.renderer continue;

            target := win.ui;

            if !win.must_draw && !needs_frame(target) continue;

            redraw := win.must_draw;

            win.must_draw = false;
            drew := frame(target);

            zoom := target.zoom;

            set_text_input_rect(win.native, target.ime_active, target.ime_rect.x * zoom, target.ime_rect.y * zoom, target.ime_rect.h * zoom);

            if drew || redraw {
                if present(win.renderer, target, target.theme_value.background) {
                    if target == ui frames += 1;
                } else {
                    win.must_draw = true;
                    sleep_milliseconds(16);
                }
            }
        }

        reap_windows(ui);

        if options.frame_limit > 0 && frames >= options.frame_limit break;
    }

    return true;
}

// Queues a native menu selection through the same input path as its shortcut. Items without
// a key produce COMMAND events. Unknown IDs are ignored. Useful for headless menu tests too.
//
// ```jai
// ui := headless();
// defer free(*ui);
// #import "Extensions/Desktop";
// items := Menu_Item.[.{ menu = "File", title = "Open", action = 1, key = #char "O" }];
// send_menu_action(*ui, items, 1);
// assert(ui.input.events.count == 1);
// ```
send_menu_action :: (ui: *UI_State, items: [] Menu_Item, action: u16) {
    for item: items if item.action == action {
        if item.key {
            mods := Modifiers.{ shift = item.shift };
            #if OS == .MACOS mods.super = true;
            else mods.ctrl = true;
            send_key(ui, cast(Key_Code) item.key, mods);
        } else {
            send_command(ui, action);
        }

        return;
    }
}

// The pointer is read, not announced, so an idle program looks at it this often while it is over a window or a button is
// held, and this often otherwise to notice it coming back.
POINTER_NEAR_SECONDS :: 0.016;
POINTER_FAR_SECONDS :: 0.05;

// Where the system announces the pointer, an idle program still looks up this often, for what has no event (a monitor change).
IDLE_CHECK_SECONDS :: 0.5;

// How long an idle program may sleep: until the earliest timer of any window, or the next look at the pointer.
//
// - owner: the first window's UI.
// - now: the clock `ui.now` follows.
//
// ```jai
// ui := headless();
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     after(0.01, handler(u, (u: *UI_State) {}));
// });
// assert(idle_wait_seconds(*ui, 0) <= 0.01 + 0.000001);
// ```
idle_wait_seconds :: (owner: *UI_State, now: float64) -> float64 {
    wait: float64 = IDLE_CHECK_SECONDS;

    if !owner.windows.count return min(POINTER_FAR_SECONDS, timer_wait(owner, now));

    for win: owner.windows {
        if win.closing continue;

        wait = min(wait, pointer_wait(win.pointer_events, win.pointer_inside || win.ui.input.mouse_down));
        wait = min(wait, timer_wait(win.ui, now));
    }

    return wait;
}

// How long a window lets an idle program sleep for the pointer's sake: not at all where the system announces the pointer,
// else the time to the next look at it.
//
// ```jai
// assert(pointer_wait(true, true) == IDLE_CHECK_SECONDS);
// assert(pointer_wait(false, true) == POINTER_NEAR_SECONDS);
// assert(pointer_wait(false, false) == POINTER_FAR_SECONDS);
// ```
pointer_wait :: (announced: bool, near: bool) -> float64 {
    if announced return IDLE_CHECK_SECONDS;
    if near return POINTER_NEAR_SECONDS;

    return POINTER_FAR_SECONDS;
}

timer_wait :: (ui: *UI_State, now: float64) -> float64 {
    due := next_wake(ui);
    if due <= 0 return IDLE_CHECK_SECONDS;

    return max(due - now, 0.001);
}

#scope_module

clipboard_window: Window_Type;

// Make the OS window and surface for a window `open_window` is adding to a running app.
open_native :: (owner: *UI_State, win: *UI_Window, options: Window_Options) -> bool {
    native := options.native;

    if native == NO_WINDOW {
        #if OS == .LINUX default := 0;
        else default := -1;

        if !owner.hooks.create_window return false;

        native = owner.hooks.create_window(cast(int) round_half_up(options.width * owner.zoom), cast(int) round_half_up(options.height * owner.zoom), options.title, ifx options.positioned then options.x else default, ifx options.positioned then options.y else default);
        win.owns_native = true;
    }

    if native == NO_WINDOW return false;

    point_w, point_h := window_points(native);
    pixel_w, pixel_h := webgpu_window_size(native);

    win.renderer = create_window_renderer(native, pixel_w, pixel_h, owner.gpu, owner.vsync);

    if !win.renderer {
        if win.owns_native close_window(native);
        return false;
    }

    win.native = native;
    win.ui.native_window = native;
    win.scale = ifx point_w > 0 then cast(float) pixel_w / point_w else 1.0;
    win.ui.size = .{ cast(float) point_w / win.ui.zoom, cast(float) point_h / win.ui.zoom };
    win.last_x = -1;
    win.last_y = -1;
    win.must_draw = true;
    refresh_geometry(win);
    watch_pixel_scale(native);
    win.pointer_events = watch_pointer(native);

    return true;
}

// Read where the OS put a window.
refresh_geometry :: (win: *UI_Window) {
    if !win || win.native == NO_WINDOW return;

    x, y, _, _, ok := get_dimensions(win.native, false);

    if ok {
        win.x = cast(float) x;
        win.y = cast(float) y;
    }
}

// The size or the monitor of an OS window changed: match its surface, layout and scale to it.
sync_native_window :: (owner: *UI_State, native: Window_Type) {
    win := window_for_native(owner, native);

    if !win || !win.renderer return;

    target := win.ui;
    pixel_w, pixel_h := webgpu_window_size(win.native);
    point_w, point_h := window_points(win.native);

    // A size is whole system points divided by the zoom: a difference under a thousandth is rounding.
    zoom := target.zoom;

    if pixel_w != win.renderer.width || pixel_h != win.renderer.height || abs(cast(float) point_w / zoom - target.size.x) > 0.001 || abs(cast(float) point_h / zoom - target.size.y) > 0.001 {
        resize_target(win.renderer, pixel_w, pixel_h);
        resize(target, cast(float) point_w / zoom, cast(float) point_h / zoom);
        if target.root invalidate_all_paint(target.root);
        win.must_draw = true;
    }

    set_window_scale(owner, win.id, ifx point_w > 0 then cast(float) pixel_w / point_w else 1.0);
}

// Send each OS window the pointer position it should know. A window hears it while the pointer is over
// it, while one of its buttons is held (drag capture), and once more as the pointer leaves.
poll_pointers :: (owner: *UI_State) {
    for win: owner.windows {
        if win.closing || win.native == NO_WINDOW continue;

        x, y, ok := get_mouse_pointer_position(win.native, false);

        if !ok continue;

        target := win.ui;
        zoom := target.zoom;
        inside := x >= 0 && y >= 0 && cast(float) x < target.size.x * zoom && cast(float) y < target.size.y * zoom;
        held := target.input.mouse_down || target.other_pressed != null;
        moved := x != cast(int) win.last_x || y != cast(int) win.last_y; // both hold whole system points

        if moved && (inside || held || win.pointer_inside) {
            win.last_x = cast(float) x;
            win.last_y = cast(float) y;
            send_mouse_move(target, win.last_x / zoom, win.last_y / zoom);
        }

        if inside && !win.pointer_inside refresh_cursor(target);

        win.pointer_inside = inside;
    }
}

// Close every window but the first, with their renderers, before the GPU goes.
release_other_windows :: (owner: *UI_State) {
    for win: owner.windows if win.ui != owner win.closing = true;
    reap_windows(owner);
}

window_points :: (window: Window_Type) -> width: s32, height: s32 {
    _, _, w, h, ok := get_dimensions(window, false);
    if !ok return 0, 0;
    return w, h;
}

translate_event :: (ui: *UI_State, event: Event) {
    mods: Modifiers;
    mods.shift = event.shift_pressed;
    mods.ctrl = event.ctrl_pressed;
    mods.alt = event.alt_pressed;
    mods.super = event.cmd_meta_pressed;

    if event.type == {
        case .QUIT;
            ui.quit = true;
        case .KEYBOARD;
            if event.key_code == .MOUSE_BUTTON_LEFT || event.key_code == .MOUSE_BUTTON_RIGHT || event.key_code == .MOUSE_BUTTON_MIDDLE {
                button := Mouse_Button.LEFT;
                if event.key_code == .MOUSE_BUTTON_RIGHT button = .RIGHT;
                if event.key_code == .MOUSE_BUTTON_MIDDLE button = .MIDDLE;

                if event.key_pressed send_mouse_down(ui, button);
                else send_mouse_up(ui, button);
            } else if event.key_pressed {
                send_key(ui, event.key_code, mods, event.repeat);
            }
        case .TEXT_INPUT;
            // Shortcuts (Cmd+C, Ctrl+V) arrive as text too; they are keys, not typing.
            if primary_held(mods) && !mods.alt return;

            array_add(*ui.input.events, .{ kind = .TEXT, character = event.utf32, mods = mods });
        case .WINDOW;
            if event.window_event_type == .LOST_FOCUS set_focus(ui, null);
            if event.window_event_type == .GAINED_FOCUS refresh_cursor(ui);
        case .MOUSE_WHEEL;
            // A trackpad's points move the content by as many points on screen; a notched wheel moves it by lines.
            amount := -cast(float) event.wheel_delta;

            if event.wheel_precise {
                amount /= ui.zoom;

                if event.key_code == .UNKNOWN send_scroll(ui, amount, 0);
                else send_scroll(ui, 0, amount);
            } else {
                scale := cast(float) abs(event.typical_wheel_delta);
                if scale == 0 scale = 1;

                amount /= scale;

                if event.key_code == .UNKNOWN send_wheel(ui, amount, 0);
                else send_wheel(ui, 0, amount);
            }
        case; // Other members deliberately do nothing.
    }
}

platform_create_window :: (width: int, height: int, title: string, x: int, y: int) -> Window_Type {
    return create_window(width, height, title, x, y);
}

// The UI whose top row is the first window's title bar.
integrated_ui: *UI_State;

platform_window_hit :: (window: Window_Type, x: float, y: float) -> Window_Hit {
    if !integrated_ui return .CLIENT;

    return window_hit_at(integrated_ui, x, y);
}

platform_set_cursor :: (window: Window_Type, kind: Cursor_Kind) {
    cursor: Mouse_Cursor;

    if #complete kind == {
        case .ARROW; cursor = .ARROW;
        case .TEXT; cursor = .TEXT;
        case .RESIZE_HORIZONTAL; cursor = .RESIZE_HORIZONTAL;
        case .RESIZE_VERTICAL; cursor = .RESIZE_VERTICAL;
        case .HAND; cursor = .HAND;
    }

    set_mouse_cursor(window, cursor, force = true);
}

platform_clipboard_get :: () -> string {
    #if OS == .LINUX {
        text := os_clipboard_get_text(clipboard_window);
    } else {
        text := os_clipboard_get_text();
    }

    defer free(text.data);

    return copy_string_to_temp(text);
}

platform_clipboard_set :: (text: string) {
    #if OS == .LINUX {
        os_clipboard_set_text(clipboard_window, text);
    } else {
        os_clipboard_set_text(text);
    }
}

copy_string_to_temp :: (text: string) -> string {
    return copy_string(text,, temp);
}
