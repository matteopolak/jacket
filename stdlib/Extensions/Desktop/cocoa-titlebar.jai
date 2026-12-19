#scope_module
// The content view runs under a transparent title bar. A press on the part the program calls the caption drags the
// window (a double click zooms it); AppKit's own title bar no longer sits there to do it.
Title_Hook :: struct {
    window: *void;
    hit: Window_Hit_Proc;
}

title_hooks: [..] Title_Hook;
last_caption_click: float64; // the time of the last press on the caption, 0 once it counted as a double click

FULL_SIZE_CONTENT_VIEW :: 1 << 15;
FULL_SCREEN :: 1 << 14;
ZOOM_BUTTON :: 2;
TITLE_HIDDEN :: 1;
DEFAULT_TITLE_HEIGHT :: 28.0;

integrate_title_bar :: (window: WT.Window_Type, hit: Window_Hit_Proc) -> Title_Insets {
    pool := autorelease_pool();

    defer release(pool);

    argument_message(window, "setStyleMask:", result_message(window, "styleMask", u64) | FULL_SIZE_CONTENT_VIEW);
    argument_message(window, "setTitlebarAppearsTransparent:", cast(s8) 1);
    argument_message(window, "setTitleVisibility:", cast(s64) TITLE_HIDDEN);

    view := result_message(window, "contentView", *void);

    install_cursor_view(view);

    found := false;

    for *title_hooks if it.window == window {
        it.hit = hit;
        found = true;
    }

    if !found {
        if !title_hooks.allocator.proc title_hooks.allocator = context.default_allocator;
        array_add(*title_hooks, .{ window, hit });
    }

    return current_insets(window);
}

// The space the title bar's controls take now. A window in full screen has no traffic lights, and its title bar
// only slides in over the content, so nothing is reserved.
current_insets :: (window: WT.Window_Type) -> Title_Insets {
    insets: Title_Insets;

    if (result_message(window, "styleMask", u64) & FULL_SCREEN) != 0 return insets;

    layout := result_message(window, "contentLayoutRect", Objc_Api.NSRect);

    insets.height = cast(float) (content_size(window).height - layout.size.height);

    if insets.height <= 0 insets.height = DEFAULT_TITLE_HEIGHT;

    zoom := argument_result_message(window, "standardWindowButton:", cast(s64) ZOOM_BUTTON, *void);

    if zoom {
        frame := result_message(zoom, "frame", Objc_Api.NSRect);
        insets.left = cast(float) (frame.origin.x + frame.size.width) + 8;
    }

    return insets;
}

// What a double click on the title bar does, from the system setting: "Maximize" (the default), "Minimize" or "None".
double_click_action :: () -> action: Window_Action, enabled: bool {
    defaults := result_message(Objc_Api.objc_getClass("NSUserDefaults"), "standardUserDefaults", *void);
    value := argument_result_message(defaults, "stringForKey:", native_string("AppleActionOnDoubleClick"), *void);

    if !value return .TOGGLE_MAXIMIZE, true;

    text := Objc_Api.to_string(cast(*Objc_Api.NSString) value);

    if text == "Minimize" return .MINIMIZE, true;
    if text == "None" return .TOGGLE_MAXIMIZE, false;

    return .TOGGLE_MAXIMIZE, true;
}

perform_window_action :: (window: WT.Window_Type, action: Window_Action) {
    nothing: *void;

    if #complete action == {
        case .MINIMIZE; argument_message(window, "miniaturize:", nothing);
        case .TOGGLE_MAXIMIZE; argument_message(window, "zoom:", nothing);
        case .CLOSE; argument_message(window, "performClose:", nothing);
    }
}

forget_title_bar :: (window: WT.Window_Type) {
    for title_hooks if it.window == window {
        remove it;
        break;
    }
}

// What the program says is under the pointer, for the window this view belongs to.
title_hit_at_pointer :: (window: *void) -> Window_Hit {
    for title_hooks if it.window == window {
        point := result_message(window, "mouseLocationOutsideOfEventStream", Objc_Api.NSPoint);
        height := content_size(window).height;

        return it.hit(window, cast(float) point.x, cast(float) (height - point.y));
    }

    return .CLIENT;
}

title_mouse_down :: (view: *void, selector: *void, event: *void) #c_call {
    push_context,defer_pop;
    window := result_message(view, "window", *void);

    if title_hit_at_pointer(window) != .CAPTION return;

    // The window drag below runs its own loop, so count the clicks here from their times.
    stamp := result_message(event, "timestamp", float64);
    interval := result_message(Objc_Api.objc_getClass("NSEvent"), "doubleClickInterval", float64);
    again := result_message(event, "clickCount", s64) >= 2 || (last_caption_click > 0 && stamp - last_caption_click <= interval);

    if again {
        last_caption_click = 0;

        action, enabled := double_click_action();

        if enabled perform_window_action(window, action);

        return;
    }

    last_caption_click = stamp;

    argument_message(window, "performWindowDragWithEvent:", event);
}

current_title_insets :: (window: WT.Window_Type) -> Title_Insets {
    for title_hooks if it.window == window return current_insets(window);
    return .{};
}
