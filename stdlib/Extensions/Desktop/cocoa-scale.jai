#scope_module
// AppKit posts a notification from the window itself when its backing scale changes, which is when the window moves to a
// display with another scale. One observer serves every watched window.
scale_observer: *void;

install_scale_observer :: () {
    if scale_observer return;

    cls := Objc_Api.objc_allocateClassPair(Objc_Api.objc_getClass("NSObject"), "JacketDesktopScaleObserver", 0);

    assert(cls != null, "scale observer class allocation failed");
    added := Objc_Api.class_addMethod(cls, Objc_Api.selector("scaleChanged:"), cast(Objc_Api.IMP) scale_notification, "v@:@");

    assert(added != 0, "scale observer registration failed");
    Objc_Api.objc_registerClassPair(cls);
    scale_observer = Cocoa_Window.result_message(cls, "new", *void);
    assert(scale_observer != null, "scale observer allocation failed");
    center := Objc_Api.NSNotificationCenter.defaultCenter();

    Objc_Api.NSNotificationCenter.addObserver(center, cast(Objc_Api.id) scale_observer, Objc_Api.selector("scaleChanged:"), cast(*Objc_Api.NSString) Cocoa_Window.native_string("NSWindowDidChangeBackingPropertiesNotification"), null);
}

scale_notification :: (#discard receiver: *void, #discard selector: *void, notification: *void) #c_call {
    push_context,defer_pop;
    window := Cocoa_Window.result_message(notification, "object", WT.Window_Type);

    scale_changed(window, get_pixel_scale(window));
}
