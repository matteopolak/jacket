#scope_module
// Intercept only while the extension pumps Input. Return ordinary events unchanged; consumed
// shortcuts and text never reach Input's ordinary key/text translator, avoiding duplicate edits.
Next_Event :: #type (receiver: *void, selector: Objc_Api.Selector, mask: u64, until: *void, mode: *void, dequeue: s8) -> *void #c_call;
previous_next: Next_Event;

// The application's event method is replaced once; the replacement only acts while `update_events` pumps.
intercepting: bool;

pump_cocoa :: () {
    if !intercepting {
        cls := Objc_Api.objc_getClass("NSApplication");
        method := get_instance_method(cls, Objc_Api.selector("nextEventMatchingMask:untilDate:inMode:dequeue:"));

        previous_next = cast(Next_Event) replace_implementation(method, cast(Objc_Api.IMP) desktop_next_event);
        intercepting = true;
    }

    I.update_window_events();
}

watch_pointer_cocoa :: (window: WT.Window_Type) -> bool {
    Cocoa_Window.watch_pointer(window);

    return true;
}

wait_cocoa :: (seconds: float64) -> bool {
    return Cocoa_Window.wait_for_event(seconds);
}

desktop_next_event :: (receiver: *void, selector: Objc_Api.Selector, mask: u64, until: *void, mode: *void, dequeue: s8) -> *void #c_call {
    push_context,defer_pop;

    while true {
        event := previous_next(receiver, selector, mask, until, mode, dequeue);
        if !pumping_events || !event || !dequeue return event;
        if result_message(event, "type", u64) != 10 return event;

        window := result_message(event, "window", *void);
        consumed := false;

        for menu: menus if menu.window == window {
            if argument_result_message(menu.handle, "performKeyEquivalent:", event, s8) != 0 consumed = true;
        }

        if consumed continue;

        flags := result_message(event, "modifierFlags", u64);
        if text_input_enabled(window) && (flags & ((1 << 20) | (1 << 18))) == 0 {
            if interpret_text_key(window, event) continue;
        }

        return event;
    }
}

get_instance_method :: (class: Objc_Api.Class, selector: Objc_Api.Selector) -> *void #c_call {
    return cast(*void) Objc_Api.class_getInstanceMethod(class, cast(Objc_Api.SEL) selector);
}

replace_implementation :: (method: *void, implementation: Objc_Api.IMP) -> Objc_Api.IMP #c_call {
    return Objc_Api.method_setImplementation(cast(Objc_Api.Method) method, implementation);
}

// Input's lifecycle observer announces the close from NSWindowWillCloseNotification.
close_native_window :: (window: WT.Window_Type) {
    Cocoa_Window.close_window(window);
}
