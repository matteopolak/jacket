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
