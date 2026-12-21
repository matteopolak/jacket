// macOS: a CAMetalLayer as the backing layer of a window's content view, for
// WGPUSurfaceSourceMetalLayer. Plain objc_msgSend calls keep this independent of the AppKit bindings.

#scope_module

webgpu_metal_layer :: (window: Window_Type) -> *void {
    if !window return null;

    view := msg_ptr(window, sel("contentView"));
    if !view return null;

    layer_class := objc_getClass("CAMetalLayer");
    if !layer_class {
        log_error("WebGPU: CAMetalLayer is not available (QuartzCore is loaded with wgpu-native; create the instance first)");
        return null;
    }

    layer := msg_ptr(layer_class, sel("layer"));

    msg_set_bool(view, sel("setWantsLayer:"), 1);
    msg_set_ptr(view, sel("setLayer:"), layer);
    msg_set_f64(layer, sel("setContentsScale:"), msg_f64(window, sel("backingScaleFactor")));

    return layer;
}

// The content view's size in pixels (points times the backing scale).
webgpu_macos_drawable_size :: (window: Window_Type) -> width: s32, height: s32 {
    WC :: #import "Window_Creation";
    _, _, w, h, _ := WC.get_dimensions(window, false);
    scale := msg_f64(window, sel("backingScaleFactor"));
    return cast(s32) (w * scale), cast(s32) (h * scale);
}

sel :: (name: string) -> *void {
    buffer: [128] u8;
    assert(name.count < buffer.count);
    memcpy(buffer.data, name.data, name.count);
    return sel_registerName(buffer.data);
}

objc_getClass :: (name: string) -> *void {
    buffer: [128] u8;
    assert(name.count < buffer.count);
    memcpy(buffer.data, name.data, name.count);
    return objc_getClass_c(buffer.data);
}

Objc :: #import "internal/objc-runtime";

sel_registerName :: Objc.sel_registerName;
objc_getClass_c :: Objc.objc_getClass;

msg_ptr :: (receiver: *void, selector: *void) -> *void #c_call {
    send := cast((receiver: *void, selector: *void) -> *void #c_call) Objc.objc_msgSend;
    return send(receiver, selector);
}

msg_f64 :: (receiver: *void, selector: *void) -> float64 #c_call {
    send := cast((receiver: *void, selector: *void) -> float64 #c_call) Objc.objc_msgSend;
    return send(receiver, selector);
}

msg_set_ptr :: (receiver: *void, selector: *void, value: *void) #c_call {
    send := cast((receiver: *void, selector: *void, value: *void) #c_call) Objc.objc_msgSend;
    send(receiver, selector, value);
}

msg_set_bool :: (receiver: *void, selector: *void, value: s8) #c_call {
    send := cast((receiver: *void, selector: *void, value: s8) #c_call) Objc.objc_msgSend;
    send(receiver, selector, value);
}

msg_set_f64 :: (receiver: *void, selector: *void, value: float64) #c_call {
    send := cast((receiver: *void, selector: *void, value: float64) #c_call) Objc.objc_msgSend;
    send(receiver, selector, value);
}

// What the static libwgpu_native.a needs when `jaic` links it.
wgpu_metal :: #system_library,link_always "Metal"; @native(external)
wgpu_quartz_core :: #system_library,link_always "QuartzCore"; @native(external)
wgpu_foundation :: #system_library,link_always "Foundation"; @native(external)
wgpu_core_foundation :: #system_library,link_always "CoreFoundation"; @native(external)
wgpu_iconv :: #system_library,link_always "iconv"; @native(external)
