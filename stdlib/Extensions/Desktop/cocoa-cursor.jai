#scope_module
// The cursor is a cursor rectangle over the content view. AppKit re-applies rectangles as the pointer moves, so the
// shape survives the resets that a plain `-set` does not. The view's class gets a `resetCursorRects` that adds the
// rectangle for the cursor stored on the view.
cursor_key: u64;

// A class a cursor subclass was made from, with the subclass.
Cursor_Class :: struct {
    base: Objc_Api.Class;
    made: Objc_Api.Class;
}

cursor_classes: [..] Cursor_Class;

apply_cursor :: (window: WT.Window_Type, cursor: Mouse_Cursor) {
    pool := autorelease_pool();

    defer release(pool);

    view := result_message(window, "contentView", *void);

    if !view return;

    install_cursor_view(view);

    selector: string;

    if #complete cursor == {
        case .ARROW; selector = "arrowCursor";
        case .TEXT; selector = "IBeamCursor";
        case .RESIZE_HORIZONTAL; selector = "resizeLeftRightCursor";
        case .RESIZE_VERTICAL; selector = "resizeUpDownCursor";
        case .HAND; selector = "pointingHandCursor";
    }

    // The shared cursors live as long as the process, so the view only borrows it.
    shape := result_message(Objc_Api.objc_getClass("NSCursor"), selector, *void);

    set_association(view, *cursor_key, shape, 0);
    argument_message(window, "invalidateCursorRectsForView:", view);
    void_message(shape, "set");
}

// Gives the view a class whose `resetCursorRects` adds the cursor rectangle and whose `mouseDown:` drags the window by
// its title bar. A class that already has it is kept.
install_cursor_view :: (view: *void) {
    current := object_get_class(view);
    method := get_instance_method(current, Objc_Api.selector("resetCursorRects"));

    if method && method_implementation(method) == cast(Objc_Api.IMP) cursor_reset_rects return;

    made: Objc_Api.Class;

    for cursor_classes if it.base == current {
        made = it.made;
        break;
    }

    if !made {
        name := Basic.tprint("JacketDesktopCursorView%", cursor_classes.count);

        made = Objc_Api.objc_allocateClassPair(current, Basic.temp_c_string(name), 0);

        Basic.assert(made != null);
        resets := Objc_Api.class_addMethod(made, Objc_Api.selector("resetCursorRects"), cast(Objc_Api.IMP) cursor_reset_rects, "v@:");

        Basic.assert(resets != 0);
        presses := Objc_Api.class_addMethod(made, Objc_Api.selector("mouseDown:"), cast(Objc_Api.IMP) title_mouse_down, "v@:@");

        Basic.assert(presses != 0);
        Objc_Api.objc_registerClassPair(made);

        if !cursor_classes.allocator.proc cursor_classes.allocator = context.default_allocator;

        array_add(*cursor_classes, .{ current, made });
    }

    object_set_class(view, made);
}

cursor_reset_rects :: (view: *void, selector: *void) #c_call {
    push_context,defer_pop;
    shape := get_association(view, *cursor_key);

    if !shape return;

    Add :: #type (receiver: *void, selector: Objc_Api.Selector, rect: Objc_Api.NSRect, cursor: *void) #c_call;
    add := cast(Add) desktop_send;

    add(view, Objc_Api.selector("addCursorRect:cursor:"), result_message(view, "bounds", Objc_Api.NSRect), shape);
}

method_implementation :: (method: *void) -> Objc_Api.IMP #c_call {
    return Objc_Api.method_getImplementation(cast(Objc_Api.Method) method);
}
