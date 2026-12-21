// The Objective-C runtime calls the window, clipboard, cursor, WebGPU and binding helpers share, over the generated
// declarations of `internal/bindings/objc-sdk`.
//
// Declaring them links nothing until a caller uses one, so portable code may import this module. Untyped pointers stand for classes, selectors and objects, so a caller needs no binding module to look
// one up. `objc_msgSend` is passed on as the SDK declares it: each caller casts it to the signature of its own message.

#scope_file
Runtime :: #import "internal/bindings/objc-sdk";

#scope_export
objc_msgSend :: Runtime.objc_msgSend;
#if CPU == .X64 objc_msgSend_stret :: Runtime.objc_msgSend_stret;

// The class registered under `name`, or null.
objc_getClass :: (name: *u8) -> *void #c_call {
    return cast(*void) Runtime.objc_getClass(name);
}

objc_lookUpClass :: (name: *u8) -> *void #c_call {
    return cast(*void) Runtime.objc_lookUpClass(name);
}

// The selector named `name`, registered when it is new.
sel_registerName :: (name: *u8) -> *void #c_call {
    return cast(*void) Runtime.sel_registerName(name);
}

objc_setAssociatedObject :: (object: *void, key: *void, value: *void, policy: u64) #c_call {
    Runtime.objc_setAssociatedObject(cast(Runtime.id) object, key, cast(Runtime.id) value, cast(Runtime.objc_AssociationPolicy) policy);
}

objc_getAssociatedObject :: (object: *void, key: *void) -> *void #c_call {
    return cast(*void) Runtime.objc_getAssociatedObject(cast(Runtime.id) object, key);
}

objc_allocateClassPair :: (parent: *void, name: *u8, extra: u64) -> *void #c_call {
    return cast(*void) Runtime.objc_allocateClassPair(cast(Runtime.Class) parent, name, extra);
}

objc_disposeClassPair :: (class: *void) #c_call {
    Runtime.objc_disposeClassPair(cast(Runtime.Class) class);
}

object_getClass :: (object: *void) -> *void #c_call {
    return cast(*void) Runtime.object_getClass(cast(Runtime.id) object);
}

object_setClass :: (object: *void, class: *void) -> *void #c_call {
    return cast(*void) Runtime.object_setClass(cast(Runtime.id) object, cast(Runtime.Class) class);
}

class_getSuperclass :: (class: *void) -> *void #c_call {
    return cast(*void) Runtime.class_getSuperclass(cast(Runtime.Class) class);
}

class_getInstanceSize :: (class: *void) -> u64 #c_call {
    return Runtime.class_getInstanceSize(cast(Runtime.Class) class);
}

class_getInstanceMethod :: (class: *void, selector: *void) -> *void #c_call {
    return cast(*void) Runtime.class_getInstanceMethod(cast(Runtime.Class) class, cast(Runtime.SEL) selector);
}

method_getImplementation :: (method: *void) -> Runtime.IMP #c_call {
    return Runtime.method_getImplementation(cast(Runtime.Method) method);
}

method_setImplementation :: (method: *void, implementation: Runtime.IMP) -> Runtime.IMP #c_call {
    return Runtime.method_setImplementation(cast(Runtime.Method) method, implementation);
}

objc_getProtocol :: (name: *u8) -> *void #c_call {
    return cast(*void) Runtime.objc_getProtocol(name);
}

class_addProtocol :: (class: *void, protocol: *void) -> s8 #c_call {
    return Runtime.class_addProtocol(cast(Runtime.Class) class, cast(*Runtime.Protocol) protocol);
}
