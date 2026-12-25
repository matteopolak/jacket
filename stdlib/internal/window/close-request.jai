// AppKit closes a window as soon as its close button is pressed. A window passed to
// `ask_before_close` stays open instead: the button, `performClose:` and quitting the application
// (`terminate:`, from a menu, the Dock or a logout) become a close request, which `Input` reports
// as `.QUIT`, and the program closes the window if it agrees. Windows and X11 work this way without
// being asked.

WT :: #import "Window_Type";

// Posted by a window's delegate; `Input` turns it into a `.QUIT` event.
CLOSE_REQUESTED :: "JacketWindowCloseRequestedNotification";

#if OS == .MACOS {
    Objc_Api :: #import "internal/bindings/objc-api";
    Cocoa :: #import "internal/window/cocoa";
    Basic :: #import "Basic";

    // Gives `window` a delegate that refuses to close it. A window that has a delegate of the
    // program's own keeps that one, and closes as that one says; the same goes for the
    // application's delegate and quitting.
    ask_before_close :: (window: WT.Window_Type) {
        current := Cocoa.result_message(window, "delegate", *void);

        if current return;

        if !delegate delegate = make_delegate();

        Cocoa.argument_message(window, "setDelegate:", delegate);

        app := Cocoa.result_message(Objc_Api.objc_getClass("NSApplication"), "sharedApplication", *void);

        if !Cocoa.result_message(app, "delegate", *void) Cocoa.argument_message(app, "setDelegate:", delegate);
    }

    #scope_module

    // One serves every window: it keeps nothing, and a window does not retain its delegate.
    delegate: *void;

    make_delegate :: () -> *void {
        cls := Objc_Api.objc_allocateClassPair(Objc_Api.objc_getClass("NSObject"), "JacketCloseRequestDelegate", 0);

        Basic.assert(cls != null, "close request delegate class allocation failed");
        closes := Objc_Api.class_addMethod(cls, Objc_Api.selector("windowShouldClose:"), cast(Objc_Api.IMP) window_should_close, "c@:@");

        Basic.assert(closes != 0, "close request delegate registration failed");
        quits := Objc_Api.class_addMethod(cls, Objc_Api.selector("applicationShouldTerminate:"), cast(Objc_Api.IMP) application_should_terminate, "Q@:@");

        Basic.assert(quits != 0, "quit request delegate registration failed");
        Objc_Api.objc_registerClassPair(cls);
        made := Cocoa.result_message(cls, "new", *void);

        Basic.assert(made != null, "close request delegate allocation failed");

        return made;
    }

    window_should_close :: (#discard receiver: *void, #discard selector: *void, window: *void) -> s8 #c_call {
        push_context,defer_pop;

        post_request(window);

        return 0;
    }

    // Quitting would end the process without asking any window: ask each one that refuses to close,
    // and quit at once only when there is none. The values are `NSTerminateCancel` and `NSTerminateNow`.
    application_should_terminate :: (#discard receiver: *void, #discard selector: *void, app: *void) -> u64 #c_call {
        push_context,defer_pop;

        windows := Cocoa.result_message(app, "windows", *void);
        asked := false;

        for 0..cast(s64) Cocoa.result_message(windows, "count", u64) - 1 {
            window := Cocoa.argument_result_message(windows, "objectAtIndex:", cast(u64) it, *void);

            if Cocoa.result_message(window, "delegate", *void) != delegate continue;
            // A closed window can stay in the list: it is neither shown nor in the Dock.
            if !Cocoa.result_message(window, "isVisible", s8) && !Cocoa.result_message(window, "isMiniaturized", s8) continue;

            post_request(window);
            asked = true;
        }

        return ifx asked then 0 else 1;
    }

    post_request :: (window: *void) {
        center := Objc_Api.NSNotificationCenter.defaultCenter();
        Post :: #type (center: *void, selector: Objc_Api.Selector, name: *void, object: *void) #c_call;
        post := cast(Post) Objc_Api.objc_msgSend;

        post(cast(*void) center, Objc_Api.selector("postNotificationName:object:"), Cocoa.native_string(CLOSE_REQUESTED), window);
    }
}
