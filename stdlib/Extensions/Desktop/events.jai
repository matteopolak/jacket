// An owned composition update, ordered before Input.events_this_frame[position]. Text remains
// valid until the next update_events call. Cursor counts UTF-8 bytes; -1 means the text's end.
Composition_Event :: struct {
    window: WT.Window_Type;
    position: int;
    text: string;
    commit: bool;
    cancel: bool;
    cursor: int = -1;
}

// A window whose pixel scale changed, for example because it moved to a display with another scale or the desktop's
// text DPI was edited. `scale` is the value `get_pixel_scale` now returns.
Scale_Event :: struct {
    window: WT.Window_Type;
    scale: float;
}

// Scale changes of watched windows seen by the last `update_events` call.
scale_events: [..] Scale_Event;

// Native text messages from the last update_events call, interleaved by their position field.
composition_events: [..] Composition_Event;

// Pumps Input while enabling this extension's menu shortcuts and IME decoding. Use in place of
// Input.update_window_events, once per frame, on the window thread. Other Input APIs are unchanged.
update_events :: () {
    begin_desktop_events();
    defer pumping_events = false;
    #if OS == .MACOS pump_cocoa();
    else #if OS == .WINDOWS pump_windows();
    else pump_x11();
}

// Makes pointer movement into, over and out of `window` wake `wait_for_events`, so a program need not look at the pointer
// again and again. Returns whether this system can: macOS and Linux (X11) can, and elsewhere the program keeps looking.
//
// - window: a window made by `Window_Creation`.
//
// ```jai,no_run
// #import "Window_Creation";
// window := create_window(800, 600, "pointer");
// if !watch_pointer(window) wait_for_events(0.016);
// ```
watch_pointer :: (window: WT.Window_Type) -> bool {
    if window == WT.INVALID_WINDOW return false;

    #if OS == .MACOS return watch_pointer_cocoa(window);
    else #if OS == .LINUX return watch_pointer_x11(window);
    else return false;
}

// Waits until the system has an event for the program or `seconds` have passed, whichever comes first, so a program with
// nothing to draw sleeps instead of asking again and again. Call it on the window thread instead of pumping when there
// is nothing to do; the event stays queued for the next `update_events`.
//
// - seconds: the longest to wait, such as the time to the next timer.
//
// Returns whether an event is waiting, false when the time ran out.
//
// - macOS: blocks in the application's event queue and wakes for any event.
// - Windows: waits for a message of the thread.
// - Linux: waits for the X11 connection to become readable.
//
// ```jai,no_run
// #import "Window_Creation";
// window := create_window(800, 600, "wait");
// if wait_for_events(0.25) update_events();
// ```
wait_for_events :: (seconds: float64) -> bool {
    #if OS == .MACOS return wait_cocoa(seconds);
    else #if OS == .WINDOWS return wait_windows(seconds);
    else return wait_x11(seconds);
}

// Starts reporting scale changes of `window` through `scale_events`. Returns false for no window or one that is already
// watched. Call it on the window thread, and only pump with `update_events`: the plain `Input` pump never sees the
// change. `close_window` ends the watch.
watch_pixel_scale :: (window: WT.Window_Type) -> bool {
    if window == WT.INVALID_WINDOW return false;
    if !track_scale(window, get_pixel_scale(window)) return false;

    #if OS == .MACOS install_scale_observer();
    else #if OS == .WINDOWS install_window_hook(window);
    else watch_root_properties();

    return true;
}

// Closes a window made by `Window_Creation` and releases what this extension holds for it: composition state, the
// scale watch and queued events. Call `destroy_native_menu` first, on the window thread, and do not use the window
// afterwards. Programs that listen to `Window_Creation`'s window lifecycle hear about it as for any other close.
close_window :: (window: WT.Window_Type) {
    if window == WT.INVALID_WINDOW return;

    detach_text_input(window);
    forget_cursor(window);
    forget_title_bar(window);
    untrack_scale(window);
    close_native_window(window);
}

// Enables composition and positions candidate UI at a caret in top-left window points. Disabling
// cancels marked text. On Linux it needs an X input method; without one nothing changes and text keeps arriving as TEXT_INPUT.
set_text_input_rect :: (window: WT.Window_Type, enabled: bool, x: float, y: float, height: float) {
    #if OS == .MACOS set_text_input(window, enabled, x, y, height);
    else #if OS == .WINDOWS {
        hook := install_window_hook(window);
        if !hook return;
        hook.enabled = enabled;
        set_rect(window, enabled, x, y, height);
    } else set_text_input_x11(window, enabled, x, y, height);
}

// The mouse cursor shapes a window can show over its content.
Mouse_Cursor :: enum u8 {
    ARROW;
    TEXT; // the I-beam
    RESIZE_HORIZONTAL; // between left and right
    RESIZE_VERTICAL; // between up and down
    HAND; // the pointing hand
}

// Shows `cursor` over the content of `window` from now on. The system keeps the shape across pointer moves, so call it
// when the wanted shape changes. Asking for the shape already set does nothing unless `force` is true, which sets it
// again; use that after the system may have reset it (the app was deactivated, the pointer left the window). Call it on
// the window thread; `close_window` forgets the setting.
//
// - macOS: a cursor rectangle over the content view, which AppKit re-applies as the pointer moves.
// - Windows: the window answers WM_SETCURSOR over its client area.
// - Linux: the X11 window cursor.
//
// ```jai,no_run
// #import "Window_Creation";
// window := create_window(800, 600, "cursor");
// set_mouse_cursor(window, .HAND);
// assert(get_mouse_cursor(window) == .HAND);
// ```
set_mouse_cursor :: (window: WT.Window_Type, cursor: Mouse_Cursor, force := false) {
    if window == WT.INVALID_WINDOW return;

    for *window_cursors if it.window == window {
        if it.cursor == cursor && !force return;

        it.cursor = cursor;
        apply_cursor(window, cursor);

        return;
    }

    if !window_cursors.allocator.proc window_cursors.allocator = context.default_allocator;

    array_add(*window_cursors, .{ window, cursor });
    apply_cursor(window, cursor);
}

// The shape `set_mouse_cursor` last gave `window`; ARROW for a window it has not been called on.
get_mouse_cursor :: (window: WT.Window_Type) -> Mouse_Cursor {
    for window_cursors if it.window == window return it.cursor;
    return .ARROW;
}

// What a point of a window is, for dragging and resizing a window that draws its own title bar.
Window_Hit :: enum u8 {
    CLIENT; // the window's own content takes the pointer
    CAPTION; // dragging moves the window and a double click maximizes it
    MINIMIZE; // the program draws these three buttons; they act as clicks on the content
    MAXIMIZE; // on Windows 11 this is what shows the snap layouts
    CLOSE;
    LEFT;
    RIGHT;
    TOP;
    BOTTOM;
    TOP_LEFT;
    TOP_RIGHT;
    BOTTOM_LEFT;
    BOTTOM_RIGHT;
}

// Answers what lies at a point of the window, in the units `Input` reports the mouse in with the origin at the top
// left of the content. Called on the window thread whenever the system asks.
Window_Hit_Proc :: #type (window: WT.Window_Type, x: float, y: float) -> Window_Hit;

// Space a window's own title bar leaves for the system's controls, in points.
//
// - height: the title bar's height.
// - left: width at the left edge taken by the close, minimize and zoom buttons (macOS).
// - right: width at the right edge for the program to draw its minimize, maximize and close buttons (Windows).
Title_Insets :: struct {
    height: float;
    left: float;
    right: float;
}

// The things a title bar's buttons ask of the window.
Window_Action :: enum u8 {
    MINIMIZE;
    TOGGLE_MAXIMIZE; // maximizes, or restores a maximized window (zooms on macOS)
    CLOSE;
}

// Makes the title bar part of the window's content, and returns the space the system's controls need. Call it right after
// creating the window, on the window thread, before sizing anything to the content.
//
// - macOS: the content extends under a transparent title bar, and the traffic lights stay on top of it.
// - Windows: the frame goes into the client area, with its shadow and resize edges. The program draws the minimize,
//   maximize and close buttons.
// - Linux: the system keeps its title bar; the insets are zero.
//
// `hit` marks the part of the content that drags the window; the edges of the window resize it on Windows.
//
// ```jai,no_run
// #import "Window_Creation";
// window := create_window(800, 600, "integrated");
// insets := set_integrated_title_bar(window, (window: WT.Window_Type, x: float, y: float) -> Window_Hit {
//     return ifx y < 32 then Window_Hit.CAPTION else .CLIENT;
// });
// assert(insets.height >= 0);
// ```
set_integrated_title_bar :: (window: WT.Window_Type, hit: Window_Hit_Proc) -> Title_Insets {
    if window == WT.INVALID_WINDOW || !hit return .{};

    return integrate_title_bar(window, hit);
}

// The space the title bar's controls take now. It changes with the window, for example in full screen on macOS, so ask
// again after the window changes size. Zero for a window without an integrated title bar.
//
// ```jai,no_run
// #import "Window_Creation";
// window := create_window(800, 600, "insets");
// assert(get_title_insets(window).left >= 0);
// ```
get_title_insets :: (window: WT.Window_Type) -> Title_Insets {
    if window == WT.INVALID_WINDOW return .{};

    return current_title_insets(window);
}

// Does what a title bar button asks of the window.
//
// ```jai,no_run
// #import "Window_Creation";
// window := create_window(800, 600, "actions");
// window_action(window, .MINIMIZE);
// ```
window_action :: (window: WT.Window_Type, action: Window_Action) {
    if window == WT.INVALID_WINDOW return;

    perform_window_action(window, action);
}

// Resolves a point against the window's resize edges first, then against what the program says is there. `border` is the
// width of the edges in the same units as the point; 0 turns the edges off, as for a maximized window.
//
// ```jai
// inner := Window_Hit.CAPTION;
// assert(resolve_window_hit(800, 600, 8, 400, 20, inner) == .CAPTION);
// assert(resolve_window_hit(800, 600, 8, 400, 3, inner) == .TOP);
// assert(resolve_window_hit(800, 600, 8, 2, 2, inner) == .TOP_LEFT);
// assert(resolve_window_hit(800, 600, 0, 2, 2, inner) == .CAPTION);
// ```
resolve_window_hit :: (width: float, height: float, border: float, x: float, y: float, inner: Window_Hit) -> Window_Hit {
    if border <= 0 || x < 0 || y < 0 || x >= width || y >= height return inner;

    left := x < border;
    right := x >= width - border;
    top := y < border;
    bottom := y >= height - border;

    if top && left return .TOP_LEFT;
    if top && right return .TOP_RIGHT;
    if bottom && left return .BOTTOM_LEFT;
    if bottom && right return .BOTTOM_RIGHT;
    if left return .LEFT;
    if right return .RIGHT;
    if top return .TOP;
    if bottom return .BOTTOM;

    return inner;
}

// Restores the original native view class/window procedure before destroying the window. Also
// releases queued composition text belonging to it. Call on the window thread after the last frame.
detach_text_input :: (window: WT.Window_Type) {
    #if OS == .MACOS {
        index := -1;

        for text_windows if it == window {
            index = it_index;
            break;
        }

        view: *void;
        original: *void;

        if index >= 0 {
            view = result_message(window, "contentView", *void);
            original = get_association(view, *original_class_key);
            array_unordered_remove_by_index(*text_windows, index);

            if !text_windows.count {
                array_free(text_windows);
                text_windows = type_of(text_windows).{};
            }
        }

        if original {
            set_text_input(window, false, 0, 0, 0);
            object_set_class(view, original);
            set_association(view, *original_class_key, null, 0);
        }
    } else #if OS == .WINDOWS remove_window_hook(window);
    else release_text_context(window);

    for composition_events if it.window == window {
        free(it.text);
        remove it;
    }

    if !composition_events.count {
        array_free(composition_events);
        composition_events = type_of(composition_events).{};
    }

    for pending_composition if it.window == window {
        free(it.text);
        remove it;
    }

    if !pending_composition.count {
        array_free(pending_composition);
        pending_composition = type_of(pending_composition).{};
    }
}

#scope_module
I :: #import "Input";
Basic :: #import "Basic";

pending_composition: [..] Composition_Event;
pumping_events: bool;

Watched_Scale :: struct {
    window: WT.Window_Type;
    scale: float;
}

watched_scales: [..] Watched_Scale;
pending_scales: [..] Scale_Event;

add_default :: (array: *[..] $T, item: T) {
    if !array.allocator.proc array.allocator = context.default_allocator;
    array_add(array, item);
}

// Remembers the scale a window had when watching began. False when the window is already watched.
track_scale :: (window: WT.Window_Type, scale: float) -> bool {
    for watched_scales if it.window == window return false;

    add_default(*watched_scales, .{ window, scale });

    return true;
}

untrack_scale :: (window: WT.Window_Type) {
    for watched_scales if it.window == window {
        remove it;
        break;
    }

    for pending_scales if it.window == window remove it;
    for scale_events if it.window == window remove it;
}

// Scales come from DPI arithmetic, so equal settings give equal values, but a tolerance keeps the test honest.
same_scale :: (a: float, b: float) -> bool {
    difference := a - b;
    if difference < 0 difference = -difference;

    return difference < 0.001;
}

// Native callbacks report the scale a window has now. Only a different scale becomes an event, and a window has at most
// one event waiting: the latest.
scale_changed :: (window: WT.Window_Type, scale: float) {
    for *watched_scales if it.window == window {
        if same_scale(it.scale, scale) return;

        it.scale = scale;

        queue := *pending_scales;
        if pumping_events queue = *scale_events;

        for *queued: queue.* if queued.window == window {
            queued.scale = scale;
            return;
        }

        add_default(queue, .{ window, scale });

        return;
    }
}

begin_desktop_events :: () {
    array_reset(*scale_events);

    for pending_scales add_default(*scale_events, it);

    array_reset(*pending_scales);

    for composition_events free(it.text);

    array_reset(*composition_events);
    if !composition_events.allocator.proc composition_events.allocator = context.default_allocator;

    for pending_composition {
        event := it;
        event.position = 0;
        array_add(*composition_events, event);
    }

    array_free(pending_composition);
    pending_composition = type_of(pending_composition).{};
    pumping_events = true;
}

queue_composition :: (window: WT.Window_Type, text: string, commit: bool, cancel: bool, cursor: int = -1) {
    event := Composition_Event.{ window, I.events_this_frame.count, text, commit, cancel, cursor };

    if pumping_events {
        if !composition_events.allocator.proc composition_events.allocator = context.default_allocator;
        array_add(*composition_events, event);
    } else {
        if !pending_composition.allocator.proc pending_composition.allocator = context.default_allocator;
        array_add(*pending_composition, event);
    }
}

Window_Cursor :: struct {
    window: WT.Window_Type;
    cursor: Mouse_Cursor;
}

window_cursors: [..] Window_Cursor;

forget_cursor :: (window: WT.Window_Type) {
    for window_cursors if it.window == window {
        remove it;
        break;
    }

    if !window_cursors.count {
        array_free(window_cursors);
        window_cursors = type_of(window_cursors).{};
    }
}
