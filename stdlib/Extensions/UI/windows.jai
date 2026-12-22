// Several windows that share one UI.
//
// The first window is the `UI_State` you made. `open_window` adds more. Each one is its own
// `UI_State`, so it has its own root node, size, pixel scale, input queue, focus and display list,
// but all of them share the first one's signals, theme and GPU: a signal that two windows read
// updates both. Under `run_app` a new window is an OS window with its own surface; in a
// `headless` UI it is only the state, so tests can drive several windows without a display.

// Names one window of a UI. `open_window` returns it; it stays valid until that window is closed
// and is never reused. The first window is `MAIN_WINDOW`.
//
// ```jai
// ui := headless();
// defer free(*ui);
// id := open_window(*ui, .{ width = 300, height = 200 });
// assert(id != MAIN_WINDOW && id != Window_Id.{});
// ```
Window_Id :: struct {
    id: s64; // 0 names no window
}

// Whether two ids name the same window.
operator == :: (a: Window_Id, b: Window_Id) -> bool {
    return a.id == b.id;
}

// The window a UI starts with.
MAIN_WINDOW :: Window_Id.{ 1 };

// What to do when the user closes a window with its OS frame (see `set_close_handler` for the first
// window). It returns true to let the window close, or false when the app handled it (for example by
// docking the window's panes back into the main window and closing it itself). Make one with
// `close_handler`.
Close_Handler :: struct {
    proc: (data: *void, ui: *UI_State, window: Window_Id) -> bool;
    data: *void;
}

// A `Close_Handler` that calls `proc(data, ui, window)`.
//
// - data: passed to `proc`. It must outlive the window.
// - proc: what to run; `ui` is the first window's UI, the one `open_window` takes.
//
// ```jai
// closing := 0;
// handler := close_handler(*closing, (n: *int, ui: *UI_State, window: Window_Id) -> bool {
//     n.* += 1;
//     return true;
// });
// assert(handler.proc(handler.data, null, MAIN_WINDOW));
// assert(closing == 1);
// ```
close_handler :: (data: *$D, proc: (*D, *UI_State, Window_Id) -> bool) -> Close_Handler {
    return .{ cast((data: *void, ui: *UI_State, window: Window_Id) -> bool) proc, data };
}

// Options for `open_window`.
//
// ```jai
// options := Window_Options.{ title = "Inspector", width = 360, height = 480, x = 100, y = 80 };
// assert(options.width == 360);
// ```
Window_Options :: struct {
    title: string = "Jacket"; // copied
    width: int = 640; // logical size in points
    height: int = 480;
    x: int; // where the window's content starts on the screen, in points (when `positioned`)
    y: int;
    positioned: bool; // place the window at `x`, `y`; otherwise the system chooses (a headless window sits at 0, 0)
    scale: float = 1; // a headless window's pixel scale; an OS window has the scale of its monitor
    on_close: Close_Handler; // see `Close_Handler`; without one a closed OS frame closes the window
    native: Window_Type; // an OS window you made yourself to draw into; it stays yours to close
}

// One window of a UI: the `UI_State` that draws it and the OS side, if there is one.
UI_Window :: struct {
    id: Window_Id;
    ui: *UI_State;
    title: string; // owned
    x: float; // the screen position of its content, in points
    y: float;
    scale: float; // physical pixels per point
    native: Window_Type; // invalid for a headless window
    owns_native: bool;
    renderer: *Renderer;
    scope: *Scope; // what the window's widgets live in; null for the first window
    on_close: Close_Handler;
    must_draw: bool;
    closing: bool; // `close` was called; the window goes at the end of the frame
    last_x: float; // where the pointer was last seen in it, in the system's points (an OS window)
    last_y: float;
    pointer_inside: bool;
    pointer_events: bool; // the system announces the pointer, so an idle app need not look at it
    focused := true; // the OS window has keyboard focus (until the system says otherwise)
    resize_pending: bool; // the OS window changed size while the GPU still held frames: match the surface once it has none
}

// Open another window on `ui`, and build its widgets with `build(app)`. Returns its id, or
// `Window_Id.{}` when the OS window or its surface could not be made.
//
// - ui: the UI of the first window.
// - options: title, size, position and what to do when the OS frame is closed.
// - app: your app state, passed to `build`. It must outlive the window.
// - build: declares the window's widgets; it runs with the new window current.
//
// ```jai
// ui := headless(.{ width = 800, height = 600 });
// defer free(*ui);
// count := 0;
// mount(*ui, *count, (n: *int) {
//     label("main");
// });
// id := open_window(*ui, .{ width = 320, height = 200 }, *count, (n: *int) {
//     label("tool window");
// });
// frame_all(*ui);
// assert(window_count(*ui) == 2);
// assert(find_label(window_ui(*ui, id), "tool window") != null);
// ```
open_window :: (ui: *UI_State, options: Window_Options, app: *$T, build: (app: *T)) -> Window_Id {
    id := open_window(ui, options);

    if id != .{} mount(window_ui(ui, id), app, build);

    return id;
}

// Open another window with nothing in it yet; `mount` into `window_ui(ui, id)` to fill it.
//
// - ui: the UI of the first window.
// - options: title, size, position and what to do when the OS frame is closed.
//
// ```jai
// ui := headless();
// defer free(*ui);
// id := open_window(*ui, .{ width = 300, height = 100 });
// mount(window_ui(*ui, id), *ui, (u: *UI_State) {
//     label("later");
// });
// frame_all(*ui);
// assert(find_label(window_ui(*ui, id), "later") != null);
// ```
open_window :: (ui: *UI_State, options: Window_Options) -> Window_Id {
    owner := root_ui(ui);

    ensure_first_window(owner);

    // The shared graph has to exist before a window can put nodes in it.
    push_ui(owner);
    defer pop_ui();

    child := New(UI_State);
    win := New(UI_Window);

    owner.next_window += 1;
    win.id = .{ owner.next_window };
    win.ui = child;
    win.scale = options.scale;
    win.x = cast(float) options.x;
    win.y = cast(float) options.y;
    win.on_close = options.on_close;
    win.title = copy_string(options.title);
    win.native = options.native;

    child.owner = owner;
    child.window = win;
    child.zoom = owner.zoom;
    child.size = .{ cast(float) options.width, cast(float) options.height };
    child.theme_value = owner.theme_value;
    child.system_fonts = owner.system_fonts;
    child.now = owner.now;
    child.hooks = owner.hooks;

    if owner.live && !open_native(owner, win, options) {
        free(win.title.data);
        free(child);
        free(win);
        return .{};
    }

    set_scale(*child.text, win.scale * child.zoom);
    load_window_fonts(child);

    // The window's widgets belong to a scope of their own, so closing the window frees them.
    r := context.reactive;
    outer := r.owner;

    r.owner = null;
    win.scope = scope();
    r.owner = outer;

    push_scope(win.scope);
    push_ui(child);
    pop_ui();
    pop_scope();

    array_add(*owner.windows, win);

    return win.id;
}

// Close a window. The window goes away at the end of the next `frame_all` (or `run_app` frame),
// so it is safe to call from a handler of its own widgets. Closing `MAIN_WINDOW` ends `run_app`.
//
// - ui: the UI of the first window.
// - window: the window to close. An unknown or closed window does nothing.
//
// ```jai
// ui := headless();
// defer free(*ui);
// id := open_window(*ui, .{});
// close(*ui, id);
// assert(window_ui(*ui, id) == null); // already counted out
// frame_all(*ui);
// assert(window_count(*ui) == 1);
// ```
close :: (ui: *UI_State, window: Window_Id) {
    owner := root_ui(ui);

    if window == MAIN_WINDOW ensure_first_window(owner);

    win := find_window(owner, window);

    if !win || win.closing return;

    if win.ui == owner {
        owner.quit = true;
        return;
    }

    win.closing = true;
}

// Ask `handler` when the user closes a window with its OS frame, in place of the handler it had.
// For `MAIN_WINDOW` a refusal keeps the app running: keep what would be lost, then call
// `close(ui, MAIN_WINDOW)`, which does not ask again.
//
// - ui: the UI of the first window.
// - window: an open window; an unknown or closed one does nothing.
// - handler: from `close_handler`; `.{}` closes without asking.
//
// ```jai
// ui := headless();
// defer free(*ui);
// unsaved := true;
// set_close_handler(*ui, MAIN_WINDOW, close_handler(*unsaved, (unsaved: *bool, ui: *UI_State, window: Window_Id) -> bool {
//     return !unsaved.*;
// }));
// ```
set_close_handler :: (ui: *UI_State, window: Window_Id, handler: Close_Handler) {
    owner := root_ui(ui);

    if window == MAIN_WINDOW ensure_first_window(owner);

    win := find_window(owner, window);

    if win {
        win.on_close = handler;
        hold_native_close(win);
    }
}

// The UI that draws `window`: queue input on it and run its frames. Null for an unknown or closing window.
//
// - ui: the UI of the first window.
// - window: which window.
//
// ```jai
// ui := headless();
// defer free(*ui);
// assert(window_ui(*ui, MAIN_WINDOW) == *ui);
// id := open_window(*ui, .{});
// assert(window_ui(*ui, id) != *ui);
// ```
window_ui :: (ui: *UI_State, window: Window_Id) -> *UI_State {
    owner := root_ui(ui);

    if window == MAIN_WINDOW return owner;

    win := find_window(owner, window);

    if !win || win.closing return null;

    return win.ui;
}

// Which window a UI draws.
//
// - ui: the UI of any window.
//
// ```jai
// ui := headless();
// defer free(*ui);
// id := open_window(*ui, .{});
// assert(window_id(window_ui(*ui, id)) == id);
// assert(window_id(*ui) == MAIN_WINDOW);
// ```
window_id :: (ui: *UI_State) -> Window_Id {
    if !ui.window return MAIN_WINDOW;
    return ui.window.id;
}

// How many windows are open.
//
// ```jai
// ui := headless();
// defer free(*ui);
// assert(window_count(*ui) == 1);
// open_window(*ui, .{});
// assert(window_count(*ui) == 2);
// ```
window_count :: (ui: *UI_State) -> int {
    owner := root_ui(ui);
    count := 1;

    for owner.windows if it.ui != owner && !it.closing count += 1;

    return count;
}

// The ids of the open windows, the first window first. The array lives in temporary storage.
//
// ```jai
// ui := headless();
// defer free(*ui);
// second := open_window(*ui, .{});
// ids := window_ids(*ui);
// assert(ids.count == 2 && ids[0] == MAIN_WINDOW && ids[1] == second);
// ```
window_ids :: (ui: *UI_State) -> [] Window_Id {
    owner := root_ui(ui);
    ids: [..] Window_Id;
    ids.allocator = temp;

    array_add(*ids, MAIN_WINDOW);

    for owner.windows if it.ui != owner && !it.closing array_add(*ids, it.id);

    return ids;
}

// Where a window's content is on the screen and how big it is. The two halves are in different
// units when the UI is zoomed: `x` and `y` are screen positions in the system's points, `w` and `h`
// are the window's size in its own UI points, which cover `ui_zoom` system points each.
//
// - ui: the UI of the first window.
// - window: which window.
//
// ```jai
// ui := headless(.{ width = 800, height = 600 });
// defer free(*ui);
// id := open_window(*ui, .{ width = 300, height = 200, x = 50, y = 60, positioned = true });
// rect := window_rect(*ui, id);
// assert(rect.x == 50 && rect.y == 60 && rect.w == 300 && rect.h == 200);
// ```
window_rect :: (ui: *UI_State, window: Window_Id) -> UI_Rect {
    target := window_ui(ui, window);

    if !target return .{};

    win := window_record(target);

    return .{ win.x, win.y, target.size.x, target.size.y };
}

// The physical pixels per point of a window's display: 2 on a Retina display, 1 on an ordinary one.
// The zoom is not part of it; see `ui_zoom`.
//
// - ui: the UI of the first window.
// - window: which window.
//
// ```jai
// ui := headless(.{ scale = 1 });
// defer free(*ui);
// id := open_window(*ui, .{ scale = 2 });
// assert(window_scale(*ui, id) == 2 && window_scale(*ui, MAIN_WINDOW) == 1);
// ```
window_scale :: (ui: *UI_State, window: Window_Id) -> float {
    target := window_ui(ui, window);

    if !target return 1;

    return window_record(target).scale;
}

// Smallest and largest zoom `set_zoom` accepts.
MIN_ZOOM :: 0.25;
MAX_ZOOM :: 4.0;

// Zoom every window of a UI: layout, fonts, hit-testing and drawing all grow or shrink together.
// A window keeps the points the system gave it, so at zoom 2 it lays out half as many points, each
// twice as big, and text is rasterized again at the larger size. The display's own scale (Retina)
// is separate and stays as it is. Windows opened later have the same zoom.
//
// - ui: the UI of any window.
// - zoom: 1 is the normal size, 2 doubles it. Clamped to `MIN_ZOOM` through `MAX_ZOOM`.
//
// ```jai
// ui := headless(.{ width = 400, height = 300 });
// defer free(*ui);
// set_zoom(*ui, 2);
// assert(ui_zoom(*ui) == 2);
// assert(ui.size.x == 200 && ui.text.scale == 2);
// ```
set_zoom :: (ui: *UI_State, zoom: float) {
    owner := root_ui(ui);

    ensure_first_window(owner);

    value := clamp(zoom, MIN_ZOOM, MAX_ZOOM);

    // jailint: allow(float_equality): only an identical zoom is no change
    if owner.zoom == value return;

    previous := owner.zoom;

    owner.zoom = value;

    for win: owner.windows {
        target := win.ui;

        target.zoom = value;
        target.size = .{ target.size.x * previous / value, target.size.y * previous / value };
        set_scale(*target.text, win.scale * value);
        target.layout_pending = true;
        target.paint_pending = true;
        target.draw_stale = true;
        win.must_draw = true;

        if target.root invalidate_all_paint(target.root);
    }
}

// The zoom of a UI's windows: 1 unless `set_zoom` changed it.
//
// - ui: the UI of any window.
//
// ```jai
// ui := headless();
// defer free(*ui);
// assert(ui_zoom(*ui) == 1);
// ```
ui_zoom :: (ui: *UI_State) -> float {
    return root_ui(ui).zoom;
}

// The zooms Zoom In and Zoom Out step through, smallest first.
ZOOM_STEPS :: float.[0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0];

// The step after `zoom`: the nearest one above it (`bigger`) or below it. The largest and smallest
// steps stay where they are, and a zoom between two steps goes to the one in the chosen direction.
//
// - zoom: the current zoom.
// - bigger: true for Zoom In, false for Zoom Out.
//
// ```jai
// assert(stepped_zoom(1.0, true) == 1.1);
// assert(stepped_zoom(1.0, false) == 0.9);
// assert(stepped_zoom(2.0, true) == 2.0);
// ```
stepped_zoom :: (zoom: float, bigger: bool) -> float {
    // Steps closer than this to the zoom are the zoom itself.
    EPSILON :: 0.001;

    if bigger {
        for ZOOM_STEPS if it > zoom + EPSILON return it;
        return ZOOM_STEPS[ZOOM_STEPS.count - 1];
    }

    for < ZOOM_STEPS if it < zoom - EPSILON return it;

    return ZOOM_STEPS[0];
}

// The zoom a key press asks for, if it is a zoom shortcut: the primary key (Cmd on macOS, Ctrl
// elsewhere) with `+` or `=` to zoom in, `-` to zoom out, `0` for the normal size. A key with Alt held
// is not one. The caller applies the result (with `set_zoom`) and saves it if it keeps one.
//
// - zoom: the current zoom.
// - key, mods: the key event, from `Input_Event`.
//
// Returns the new zoom and whether the key was a zoom shortcut; when it was not, the zoom is unchanged.
//
// ```jai
// zoom, was_zoom := zoom_after_key(1.0, xx #char "=", .{ ctrl = true, super = true });
// assert(was_zoom && zoom == 1.1);
// _, was_zoom = zoom_after_key(1.0, xx #char "A", .{ ctrl = true, super = true });
// assert(!was_zoom);
// ```
zoom_after_key :: (zoom: float, key: Key_Code, mods: Modifiers) -> float, bool {
    if !primary_held(mods) || mods.alt return zoom, false;

    if key == {
        case cast(Key_Code) #char "="; #through;
        case cast(Key_Code) #char "+"; return stepped_zoom(zoom, true), true;
        case cast(Key_Code) #char "-"; #through;
        case cast(Key_Code) #char "_"; return stepped_zoom(zoom, false), true;
        case cast(Key_Code) #char "0"; return 1, true;
    }

    return zoom, false;
}

// Give a window another pixel scale, as when it moves to a monitor with a different one. Its
// text is laid out and drawn again at the new scale, times the zoom. The app loop calls this when
// the desktop reports a change; tests call it to simulate one.
//
// - ui: the UI of the first window.
// - window: which window.
// - scale: the display's physical pixels per point. Zero or less does nothing.
//
// ```jai
// ui := headless();
// defer free(*ui);
// id := open_window(*ui, .{});
// set_window_scale(*ui, id, 2);
// assert(window_scale(*ui, id) == 2 && window_scale(*ui, MAIN_WINDOW) == 1);
// ```
set_window_scale :: (ui: *UI_State, window: Window_Id, scale: float) {
    target := window_ui(ui, window);

    if !target || scale <= 0 return;

    win := window_record(target);

    // jailint: allow(float_equality): only an identical scale is no change
    if win.scale == scale && target.text.scale == scale * target.zoom return;

    win.scale = scale;
    set_scale(*target.text, scale * target.zoom);
    target.layout_pending = true;
    target.paint_pending = true;
    target.draw_stale = true;
    win.must_draw = true;

    if target.root invalidate_all_paint(target.root);
}

// Move and resize a window: its content's rectangle on the screen, in points. An OS window is
// moved by the window system, which may not honour it exactly.
//
// - ui: the UI of the first window.
// - window: which window.
// - rect: the new position and size.
//
// ```jai
// ui := headless();
// defer free(*ui);
// id := open_window(*ui, .{ width = 100, height = 100 });
// place_window(*ui, id, .{ 20, 30, 400, 300 });
// assert(window_rect(*ui, id).w == 400 && window_rect(*ui, id).x == 20);
// ```
place_window :: (ui: *UI_State, window: Window_Id, rect: UI_Rect) {
    target := window_ui(ui, window);

    if !target return;

    win := window_record(target);

    win.x = rect.x;
    win.y = rect.y;
    resize(target, rect.w, rect.h);
    win.must_draw = true;

    if win.native != NO_WINDOW && win.ui.owner {
        zoom := target.zoom;
        set_window_rect(win.native, cast(int) rect.x, cast(int) rect.y, cast(int) round_half_up(rect.w * zoom), cast(int) round_half_up(rect.h * zoom));
    }
}

// The screen position, in the system's points, of a point in a window's content.
//
// - ui: the UI of any window.
// - x: horizontal position in the window, in UI points.
// - y: vertical position in the window.
//
// ```jai
// ui := headless();
// defer free(*ui);
// id := open_window(*ui, .{ x = 100, y = 50, positioned = true });
// point := screen_point(window_ui(*ui, id), 10, 5);
// assert(point.x == 110 && point.y == 55);
// ```
screen_point :: (ui: *UI_State, x: float, y: float) -> Vec2 {
    win := window_record(ui);
    return .{ win.x + x * ui.zoom, win.y + y * ui.zoom };
}

// The window whose content covers a screen position, preferring the one opened last, or
// `Window_Id.{}` when none does.
//
// - ui: the UI of any window.
// - x: horizontal screen position, in the system's points (see `screen_point`).
// - y: vertical screen position.
//
// ```jai
// ui := headless(.{ width = 400, height = 300 });
// defer free(*ui);
// id := open_window(*ui, .{ width = 100, height = 100, x = 500, y = 0, positioned = true });
// assert(window_at(*ui, 510, 10) == id);
// assert(window_at(*ui, 10, 10) == MAIN_WINDOW);
// assert(window_at(*ui, 450, 10) == Window_Id.{});
// ```
window_at :: (ui: *UI_State, x: float, y: float) -> Window_Id {
    owner := root_ui(ui);

    ensure_first_window(owner);

    for < owner.windows {
        if it.closing continue;

        rect := UI_Rect.{ it.x, it.y, it.ui.size.x * it.ui.zoom, it.ui.size.y * it.ui.zoom };

        if contains(rect, x, y) return it.id;
    }

    return .{};
}

// Run a frame on every open window, repeating while one window's work made more for another,
// then release the windows that were closed. Returns whether any window has a new display list
// to present. A window's `frame` alone does not run the others.
//
// - ui: the UI of the first window.
//
// ```jai
// ui := headless();
// defer free(*ui);
// id := open_window(*ui, .{}, *ui, (u: *UI_State) {
//     button("In the second window");
// });
// assert(frame_all(*ui));
// assert(!frame_all(*ui));
// assert(find_role(window_ui(*ui, id), .BUTTON) != null);
// ```
frame_all :: (ui: *UI_State) -> bool {
    owner := root_ui(ui);

    if !owner.windows.count return frame(owner);

    drew := false;

    for 0..FRAME_ALL_PASSES - 1 {
        worked := false;
        index := 0;

        while index < owner.windows.count {
            win := owner.windows[index];

            index += 1;

            if win.closing || !needs_frame(win.ui) continue;

            worked = true;

            if frame(win.ui) {
                drew = true;
                win.must_draw = true;
            }
        }

        if !worked break;
    }

    reap_windows(owner);

    return drew;
}

// Whether any window has work for `frame`.
//
// - ui: the UI of the first window.
//
// ```jai
// ui := headless();
// defer free(*ui);
// open_window(*ui, .{});
// assert(any_needs_frame(*ui));
// frame_all(*ui);
// assert(!any_needs_frame(*ui));
// ```
any_needs_frame :: (ui: *UI_State) -> bool {
    owner := root_ui(ui);

    if !owner.windows.count return needs_frame(owner);

    for owner.windows if !it.closing && needs_frame(it.ui) return true;

    return false;
}

// Queue an OS event on the window it came from: the event's `window` picks the window, so two
// windows never see each other's input. Returns false when no window has that handle.
//
// - ui: the UI of the first window.
// - event: an event read with `Input`.
//
// ```jai
// #import "Input";
// #import "Window_Creation";
// ui := headless();
// defer free(*ui);
// fake := cast(Window_Type) 77;
// id := open_window(*ui, .{ native = fake });
// event: Event;
// event.type = .TEXT_INPUT;
// event.window = fake;
// event.utf32 = #char "x";
// assert(route_event(*ui, event));
// assert(window_ui(*ui, id).input.events.count == 1);
// assert(ui.input.events.count == 0);
// ```
route_event :: (ui: *UI_State, event: Event) -> bool {
    owner := root_ui(ui);
    win := window_for_native(owner, event.window);

    if !win return false;

    if event.type == .QUIT {
        request_close(owner, win);
    } else {
        if event.type == .WINDOW && event.window_event_type == .LOST_FOCUS win.focused = false;
        if event.type == .WINDOW && event.window_event_type == .GAINED_FOCUS win.focused = true;

        translate_event(win.ui, event);
    }

    return true;
}

// Whether one of the app's windows has keyboard focus. Use it to draw less while the user is
// elsewhere: a lower frame rate, or animations paused. A headless UI counts as focused.
//
// - ui: any UI of the app.
//
// ```jai
// #import "Input";
// #import "Window_Creation";
// ui := headless();
// defer free(*ui);
// fake := cast(Window_Type) 77;
// open_window(*ui, .{ native = fake });
// event: Event;
// event.type = .WINDOW;
// event.window = fake;
// event.window_event_type = .LOST_FOCUS;
// route_event(*ui, event);
// assert(app_focused(*ui)); // the first window still has it
// ```
app_focused :: (ui: *UI_State) -> bool {
    owner := root_ui(ui);
    if !owner.windows.count return true;

    for owner.windows if !it.closing && it.focused return true;
    return false;
}

// Turn waiting for the display on or off for every window of the app (see `set_vsync` for a
// renderer). Windows opened later follow it too.
//
// - ui: any UI of the app.
// - on: whether to wait.
//
// ```jai
// ui := headless();
// defer free(*ui);
// set_vsync(*ui, false);
// assert(!ui.vsync);
// ```
set_vsync :: (ui: *UI_State, on: bool) {
    owner := root_ui(ui);
    owner.vsync = on;

    for owner.windows if it.renderer && owner.hooks.set_renderer_vsync owner.hooks.set_renderer_vsync(it.renderer, on);
}

#scope_module

FRAME_ALL_PASSES :: 8;

// The window handle that names no OS window.
NO_WINDOW :: WT.INVALID_WINDOW;

// The first window's record, made when windows are first asked about.
ensure_first_window :: (owner: *UI_State) {
    if owner.windows.count return;

    win := New(UI_Window);

    win.id = MAIN_WINDOW;
    win.ui = owner;
    win.scale = owner.text.scale / owner.zoom;
    win.native = owner.native_window;
    win.title = copy_string("");
    owner.window = win;
    owner.next_window = MAIN_WINDOW.id;
    array_add(*owner.windows, win);
}

find_window :: (owner: *UI_State, id: Window_Id) -> *UI_Window {
    for owner.windows if it.id == id return it;
    return null;
}

window_for_native :: (owner: *UI_State, native: Window_Type) -> *UI_Window {
    ensure_first_window(owner);

    for owner.windows if it.native == native && native != NO_WINDOW return it;

    // A window without an OS handle (headless) is the target of an event with none.
    if native == NO_WINDOW return owner.windows[0];

    return null;
}

// The record of a UI's own window; the first window's is made on demand.
window_record :: (ui: *UI_State) -> *UI_Window {
    if !ui.window ensure_first_window(root_ui(ui));
    return ui.window;
}

// Lets the handler answer before the OS window goes. Only AppKit needs telling.
hold_native_close :: (win: *UI_Window) {
    #if OS == .MACOS {
        // Outside `run_app` there is no OS window to tell, whatever a test put in `native`.
        if win.on_close.proc && win.native != NO_WINDOW && root_ui(win.ui).live Close_Request.ask_before_close(win.native);
    }
}

// The user closed an OS frame: ask the app, then close. An open menu goes first, as it would cover what the app asks.
request_close :: (owner: *UI_State, win: *UI_Window) {
    dismiss_overlays(win.ui);

    if win.on_close.proc && !win.on_close.proc(win.on_close.data, owner, win.id) return;

    close(owner, win.id);
}

// Free the windows that were closed. Never runs inside a frame, whose effects might own them.
reap_windows :: (owner: *UI_State) {
    index := owner.windows.count - 1;

    while index >= 0 {
        win := owner.windows[index];
        if win.closing release_window(owner, win);
        index -= 1;
    }
}

// Take a secondary window out of its UI, free its widgets and state, and close its OS window.
release_window :: (owner: *UI_State, win: *UI_Window) {
    for owner.windows if it == win {
        array_ordered_remove_by_index(*owner.windows, it_index);
        break;
    }

    child := win.ui;

    if win.renderer && owner.hooks.close_renderer owner.hooks.close_renderer(win.renderer);

    if win.native != NO_WINDOW {
        detach_text_input(win.native);
        if win.owns_native close_window(win.native);
    }

    // Nodes unlink from the UI as they are freed, so the UI must still stand while its scopes go. A popup
    // still open has a scope of its own in the first window's graph, which nothing else would free.
    push_ui(owner);

    for child.overlays {
        free(it.scope);
        free(it);
    }

    child.overlays.count = 0;
    free(win.scope);
    pop_ui();

    free(child);
    free(cast(*void) child);
    release_window_record(win);
}

release_window_record :: (win: *UI_Window) {
    free(win.title.data);
    free(win);
}

// Fonts for a new window: the platform's when the first window has them, else the synthetic ones.
load_window_fonts :: (child: *UI_State) {
    if child.system_fonts {
        error := load_system_fonts(*child.text);

        if error == "" return;

        print("%\n", error);
    }

    add_synthetic_font(*child.text);
}
