// Returns a field declaration that reserves the bytes a native class adds beyond its superclass.
//
// Loads `framework_name` from `/System/Library/Frameworks` to find `class_name`, and returns `_<lowercase
// name>_data: [N] u8;` with a comment giving the sizes. The string is allocated with `context.allocator`.
// Aborts when the framework, the class or its superclass is unavailable.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 2:23:02], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 4:55:43]
create_objc_class_member_stub :: (class_name: string, framework_name: string) -> string {
    return ObjCStub.create(class_name, framework_name);
}

// Appends the Objective-C type encoding of `info` to `builder`.
//
// `pointer_depth` counts the pointers already crossed: a struct reached through two or more is written by
// name only. Aborts when `info` has no encoding.
objc_type_encode :: (builder: *String_Builder, info: *Type_Info, pointer_depth := 0) {
    ObjCEncoding.encode(builder, info, type_info(Class), type_info(id), type_info(Selector), pointer_depth);
}

// Returns the Objective-C type encoding of `info`, allocated with `context.allocator`.
//
// Aborts when `info` has no encoding.
objc_type_encode :: (info: *Type_Info) -> string {
    builder: String_Builder;
    defer ObjCBasic.free_buffers(*builder);
    objc_type_encode(*builder, info);
    return ObjCBasic.builder_to_string(*builder);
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

// Returns whether the struct `ty` has a member named `isa`.
//
// Aborts when that member's type is not `Class`.
has_isa_member :: (ty: *Type_Info_Struct) -> bool {
    return ObjCEncoding.has_isa_member(ty, type_info(Class));
}

// Creates a native class named after `type` that inherits from `parent`.
//
// Each member of `type` after the first becomes an instance variable. Returns null and logs an error when
// `parent` has no native class or the runtime cannot allocate the new one. Logs a warning when either
// class's size differs from the Jai struct's.
objc_create_class :: ($type: Type, $parent: Type) -> Class {
    return cast(Class) ObjCRegistration.create(type_info(type), type_info(parent), cast(*void) class(parent), type_info(Class), type_info(id), type_info(Selector));
}

// Adds `proc` to `my_class` as the instance method `selector_name`.
//
// `proc` must satisfy [type_check_objc_method_type]. Aborts when the runtime rejects the method.
objc_add_instance_method :: (my_class: Class, proc: Any, selector_name: string) {
    ObjCRegistration.install(cast(*void) my_class, proc, selector_name, type_info(Class), type_info(id), type_info(Selector), false);
}

// Adds `proc` to `my_class` as the class method `selector_name`.
//
// `proc` must satisfy [type_check_objc_method_type]. Aborts when the runtime rejects the method.
objc_add_class_method :: (my_class: Class, proc: Any, selector_name: string) {
    ObjCRegistration.install(cast(*void) my_class, proc, selector_name, type_info(Class), type_info(id), type_info(Selector), true);
}

#scope_file
String_Builder :: ObjCBasic.String_Builder;

ObjCBasic :: #import "Basic";
ObjCEncoding :: #import "internal/bindings/objc-encoding";
ObjCRegistration :: #import "internal/bindings/objc-registration";
ObjCStub :: #import "internal/bindings/objc-stub";
