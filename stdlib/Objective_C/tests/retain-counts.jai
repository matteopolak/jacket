// test: only(.MACOS)
// A new NSObject has retain count one; retain adds one and release subtracts one.
#import "Basic";
#import "Objective_C";

libobjc :: #library,system "objc";
msg_send :: () #foreign libobjc "objc_msgSend";

Objc :: #import "internal/objc-runtime";

sel_name :: Objc.sel_registerName;

sel_register :: (name: string) -> *void {
    return sel_name(to_c_string(name));
}

RetainCountQuery :: #type (receiver: *void, op: *void) -> u64 #c_call;

retain_count :: (object: *void) -> u64 {
    query := cast(RetainCountQuery) msg_send;
    return query(object, sel_register("retainCount"));
}

main :: () {
    init_objective_c();

    object := objc_init(cast(*NSObject) objc_alloc(objc_getClass("NSObject")));

    assert(object != null);
    print("new: %\n", retain_count(object));

    retain(object);
    print("after retain: %\n", retain_count(object));
    retain(object);
    print("after second retain: %\n", retain_count(object));

    release(object);
    print("after release: %\n", retain_count(object));
    release(object);
    print("after second release: %\n", retain_count(object));
    release(object);
}

// Ours: Objective-C runtime facade over the Apple frameworks
//= stdout
//| new: 1
//| after retain: 2
//| after second retain: 3
//| after release: 2
//| after second release: 1
