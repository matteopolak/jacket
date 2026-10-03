// Returns a field declaration that reserves the bytes a native class adds beyond its superclass.
//
// Loads `framework_name` from `/System/Library/Frameworks` to find `class_name`, and returns `_<lowercase
// name>_data: [N] u8;` with a comment giving the sizes. The string is allocated with `context.allocator`.
// Aborts when the framework, the class or its superclass is unavailable.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 2:23:02], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 4:55:43]
create_objc_class_member_stub :: (class_name: string, framework_name: string) -> string {
    return ObjCStub.create(class_name, framework_name);
}

// Returns the method type encoding of `ty`: the return type followed by each argument type.
//
// A procedure without a return value encodes it as `v`. The string is allocated with `context.allocator`.
// Aborts when `ty` has more than one return value.
// Sources: [@jblow-stream-2019-01-29-compiler-programming-reducing-dependencies, 0:25:13], [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 2:22:42]
objc_func_encode :: (ty: *Type_Info_Procedure) -> string {
    return ObjCRegistration.method_encoding(ty, type_info(Class), type_info(id), type_info(Selector));
}

// Aborts unless `ty` can implement an Objective-C method.
//
// It must use the C calling convention, return at most one value, and take a receiver followed by a
// `Selector`. The receiver is an `id`, a pointer to a struct, or a struct with an `isa` member.
// Sources: [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 2:22:42]
type_check_objc_method_type :: (ty: *Type_Info_Procedure) {
    ObjCEncoding.validate_method(ty, type_info(Class), type_info(id), type_info(Selector));
}

#scope_file
ObjCEncoding :: #import "internal/bindings/objc-encoding";
ObjCRegistration :: #import "internal/bindings/objc-registration";
ObjCStub :: #import "internal/bindings/objc-stub";
