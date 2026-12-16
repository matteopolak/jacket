// A `Type` made from a pointer that is not real type information is refused by the compiler.
#import "Basic";
#import "Compiler";

forged :: () -> Type {
    return get_type(cast(*Type_Info) 0x1234);
}

#run forged();

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "compile-time value of type Type does not refer to a type descriptor"
