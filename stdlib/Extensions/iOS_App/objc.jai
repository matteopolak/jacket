// Messages to Objective-C objects, typed by the message each call sends. `objc_msgSend` is found with `dlsym`, and a
// message is cast to the signature it has, as the Objective-C runtime's documentation requires. Every procedure here
// works without a context, so UIKit can call into the app before it has one.

#scope_module

// `CGRect` and `CGSize` on a 64-bit device: `CGFloat` is a `double`.
Rect :: struct {
    x: float64;
    y: float64;
    width: float64;
    height: float64;
}

Size :: struct {
    width: float64;
    height: float64;
}

// The class named `name`, or null when its framework is not loaded.
class_named :: (name: *u8) -> *void #c_call {
    return Runtime.objc_getClass(name);
}

// An `NSString` holding the zero-terminated UTF-8 text.
make_string :: (text: *u8) -> *void #c_call {
    return message_with(class_named("NSString"), "stringWithUTF8String:", text);
}

// `[receiver name]`, a message with no arguments that returns an object.
message :: (receiver: *void, name: *u8) -> *void #c_call {
    Send :: #type (receiver: *void, selector: *void) -> *void #c_call;
    send := cast(Send) send_function();

    return send(receiver, Runtime.sel_registerName(name));
}

// `[receiver name: argument]`, a message with one pointer argument that returns an object.
message_with :: (receiver: *void, name: *u8, argument: *void) -> *void #c_call {
    Send :: #type (receiver: *void, selector: *void, argument: *void) -> *void #c_call;
    send := cast(Send) send_function();

    return send(receiver, Runtime.sel_registerName(name), argument);
}

// `[receiver name: rect]`, a message with a `CGRect` argument that returns an object.
message_with_rect :: (receiver: *void, name: *u8, rect: Rect) -> *void #c_call {
    Send :: #type (receiver: *void, selector: *void, rect: Rect) -> *void #c_call;
    send := cast(Send) send_function();

    return send(receiver, Runtime.sel_registerName(name), rect);
}

// `[receiver name: rect]`, a setter that takes a `CGRect`.
set_rect :: (receiver: *void, name: *u8, rect: Rect) #c_call {
    Send :: #type (receiver: *void, selector: *void, rect: Rect) #c_call;
    send := cast(Send) send_function();

    send(receiver, Runtime.sel_registerName(name), rect);
}

// `[receiver name: size]`, a setter that takes a `CGSize`.
set_size :: (receiver: *void, name: *u8, size: Size) #c_call {
    Send :: #type (receiver: *void, selector: *void, size: Size) #c_call;
    send := cast(Send) send_function();

    send(receiver, Runtime.sel_registerName(name), size);
}

// `[receiver name: value]`, a setter that takes a `CGFloat`.
set_double :: (receiver: *void, name: *u8, value: float64) #c_call {
    Send :: #type (receiver: *void, selector: *void, value: float64) #c_call;
    send := cast(Send) send_function();

    send(receiver, Runtime.sel_registerName(name), value);
}

// `[receiver name]`, a message that returns a `CGFloat`.
get_double :: (receiver: *void, name: *u8) -> float64 #c_call {
    Send :: #type (receiver: *void, selector: *void) -> float64 #c_call;
    send := cast(Send) send_function();

    return send(receiver, Runtime.sel_registerName(name));
}

// `[receiver name]`, a message that returns a `CGSize`: two `CGFloat`s, returned in registers on every CPU.
get_size :: (receiver: *void, name: *u8) -> Size #c_call {
    Send :: #type (receiver: *void, selector: *void) -> Size #c_call;
    send := cast(Send) send_function();

    return send(receiver, Runtime.sel_registerName(name));
}

// `[receiver name]`, a message that returns a `CGRect`. A rectangle is returned in registers on arm64 and through a
// pointer to the caller's memory on x86-64, which has its own `objc_msgSend`.
get_rect :: (receiver: *void, name: *u8) -> Rect #c_call {
    #if CPU == .X64 {
        Send :: #type (result: *Rect, receiver: *void, selector: *void) #c_call;
        send := cast(Send) lookup("objc_msgSend_stret");
        result: Rect;

        send(*result, receiver, Runtime.sel_registerName(name));

        return result;
    } else {
        Send :: #type (receiver: *void, selector: *void) -> Rect #c_call;
        send := cast(Send) send_function();

        return send(receiver, Runtime.sel_registerName(name));
    }
}

#scope_export

// Starts an autorelease pool on this thread and returns it. Objects a message hands back without giving the caller
// ownership (a drawable from `nextDrawable`, a command buffer) are freed when the pool is popped. A thread that is not
// the main thread has no pool of its own, so a thread that draws makes one for each frame. Pass what this returns to
// [pop_autorelease_pool].
//
// ```jai,no_run,only(ios)
// #import "Basic";
// #import "Extensions/iOS_App"(MAIN = app_main);
//
// // An example needs a `main` of its own to build; an app that imports the module as above gets the module's.
// main :: () {}
//
// app_main :: () {
//     pool := push_autorelease_pool();
//     defer pop_autorelease_pool(pool);
//
//     // ... draw a frame ...
// }
// ```
push_autorelease_pool :: () -> *void {
    Push :: #type () -> *void #c_call;
    push := cast(Push) lookup("objc_autoreleasePoolPush");

    return push();
}

// Ends the pool [push_autorelease_pool] started, freeing what was handed back while it was the newest.
pop_autorelease_pool :: (pool: *void) {
    Pop :: #type (pool: *void) #c_call;
    pop := cast(Pop) lookup("objc_autoreleasePoolPop");

    pop(pool);
}

#scope_file

Runtime :: #import "internal/objc-runtime";

UIKit_Library :: #library,system,link_always "UIKit"; @native(external)
QuartzCore_Library :: #library,system,link_always "QuartzCore"; @native(external)

send_pointer: *void;

send_function :: () -> *void #c_call {
    if !send_pointer send_pointer = lookup("objc_msgSend");

    return send_pointer;
}

lookup :: (name: *u8) -> *void #c_call {
    return dlsym(RTLD_DEFAULT, name);
}
