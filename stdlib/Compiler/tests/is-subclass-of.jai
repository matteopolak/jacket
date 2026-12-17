// is_subclass_of answers the same for a direct call and for the call a procedure makes while following a `using` member.
#import "Basic";
C :: #import "Compiler";

Base :: struct {
    id: s32;
}

Derived :: struct {
    using #as base: Base;
    extra: s32;
}

Unrelated :: struct {
    value: s32;
}

main :: () {
    for first: bool.[true, false] {
        print("first_call=%\n", first);
        print("  Derived of Base: %\n", C.is_subclass_of(type_info(Derived), "Base", first));
        print("  Base of Base: %\n", C.is_subclass_of(type_info(Base), "Base", first));
        print("  Unrelated of Base: %\n", C.is_subclass_of(type_info(Unrelated), "Base", first));
    }

    print("default: %\n", C.is_subclass_of(type_info(Derived), "Base"));
}

// Cites: [@hasexd/jai-test, src/ECS.jai:4]
//= stdout
//| first_call=true
//|   Derived of Base: true
//|   Base of Base: true
//|   Unrelated of Base: false
//| first_call=false
//|   Derived of Base: true
//|   Base of Base: true
//|   Unrelated of Base: false
//| default: true
