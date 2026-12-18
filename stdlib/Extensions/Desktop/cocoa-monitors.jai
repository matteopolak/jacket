// Monitors on macOS: `NSScreen`. AppKit's origin is the bottom left of the primary screen with y up;
// everything here is flipped to the top left with y down, as `Window_Creation` reports positions.
#scope_module

os_monitors :: () -> [..] Monitor {
    monitors: [..] Monitor;
    screens := Cocoa_Window.result_message(Objc_Api.objc_getClass("NSScreen"), "screens", *void);

    if !screens return monitors;

    count := Cocoa_Window.result_message(screens, "count", u64);

    // The first screen is the one with the menu bar, whose top edge is the origin.
    top := Cocoa_Window.screen_top();

    for 0..cast(s64) count - 1 {
        screen := Cocoa_Window.argument_result_message(screens, "objectAtIndex:", cast(u64) it, *void);
        frame := Cocoa_Window.result_message(screen, "frame", Objc_Api.NSRect);
        visible := Cocoa_Window.result_message(screen, "visibleFrame", Objc_Api.NSRect);
        scale := cast(float) Cocoa_Window.result_message(screen, "backingScaleFactor", Objc_Api.CGFloat);
        monitor: Monitor;

        monitor.x = cast(int) frame.origin.x;
        monitor.y = cast(int) (top - frame.origin.y - frame.size.height);
        monitor.width = cast(int) frame.size.width;
        monitor.height = cast(int) frame.size.height;
        monitor.work_x = cast(int) visible.origin.x;
        monitor.work_y = cast(int) (top - visible.origin.y - visible.size.height);
        monitor.work_width = cast(int) visible.size.width;
        monitor.work_height = cast(int) visible.size.height;
        monitor.scale = ifx scale < 1 then 1.0 else scale;
        monitor.primary = it == 0;
        array_add(*monitors, monitor);
    }

    return monitors;
}

// Size the content first, then put the frame where its top left corner puts the content at `x`, `y`.
os_set_window_rect :: (window: WT.Window_Type, x: int, y: int, width: int, height: int) {
    Cocoa_Window.argument_message(window, "setContentSize:", Objc_Api.NSSize.{ cast(Objc_Api.CGFloat) width, cast(Objc_Api.CGFloat) height });

    frame := Cocoa_Window.result_message(window, "frame", Objc_Api.NSRect);
    content := Cocoa_Window.content_screen_rect(window);
    top := Cocoa_Window.screen_top();

    // How far the frame reaches beyond the content to the left and above (the title bar).
    left_margin := content.origin.x - frame.origin.x;
    top_margin := (frame.origin.y + frame.size.height) - (content.origin.y + content.size.height);
    point := Objc_Api.NSPoint.{ cast(Objc_Api.CGFloat) x - left_margin, top - cast(Objc_Api.CGFloat) y + top_margin };

    Cocoa_Window.argument_message(window, "setFrameTopLeftPoint:", point);
}
