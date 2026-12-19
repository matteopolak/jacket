// test: only(.MACOS) serial
// Ours: the content view of a window shows the cursor chosen with set_mouse_cursor, also after text input is installed.
#load "../module.jai";
WC :: #import "Window_Creation";

shared_cursor :: (name: string) -> *void {
    return result_message(Objc_Api.objc_getClass("NSCursor"), name, *void);
}

main :: () {
    begin_desktop_events();
    window := WC.create_window(320, 200, "cursor test", 50, 100);

    assert(window != null);
    defer close_window(window);
    view := result_message(window, "contentView", *void);

    assert(get_mouse_cursor(window) == .ARROW);

    set_mouse_cursor(window, .HAND);
    assert(get_mouse_cursor(window) == .HAND);
    assert(get_association(view, *cursor_key) == shared_cursor("pointingHandCursor"));
    method := get_instance_method(object_get_class(view), Objc_Api.selector("resetCursorRects"));

    assert(method != null && method_implementation(method) == cast(Objc_Api.IMP) cursor_reset_rects);

    set_mouse_cursor(window, .TEXT);
    assert(get_association(view, *cursor_key) == shared_cursor("IBeamCursor"));
    set_mouse_cursor(window, .RESIZE_HORIZONTAL);
    assert(get_association(view, *cursor_key) == shared_cursor("resizeLeftRightCursor"));
    set_mouse_cursor(window, .RESIZE_VERTICAL);
    assert(get_association(view, *cursor_key) == shared_cursor("resizeUpDownCursor"));

    // Text input swaps the view's class; the cursor rectangle method has to survive it.
    set_text_input_rect(window, true, 20, 40, 16);
    method = get_instance_method(object_get_class(view), Objc_Api.selector("resetCursorRects"));
    assert(method != null && method_implementation(method) == cast(Objc_Api.IMP) cursor_reset_rects);
    set_mouse_cursor(window, .ARROW);
    assert(get_association(view, *cursor_key) == shared_cursor("arrowCursor"));
    detach_text_input(window);

    forget_cursor(window);
    assert(get_mouse_cursor(window) == .ARROW);
}

//= exit 0
