// Spec conformance: docs/spec/foreign/foreign.md
#import "Basic";
#import "String";

// Foreign libraries: a library is declared at top level and foreign procedures name it.
libc :: #system_library "libc";

// #library names a library shipped with the code; a foreign procedure can name it as well.
libc_shipped :: #library "libc";

strlen_shipped :: (s: *u8) -> u64 #foreign libc_shipped "strlen";

strlen :: (s: *u8) -> u64 #foreign libc;
llabs :: (x: s64) -> s64 #foreign libc;
qsort :: (base: *void, count: u64, size: u64, compare: (*void, *void) -> s32 #c_call) #foreign libc;

// C calls: a Jai procedure with the C calling convention, usable as a callback.
compare_ints :: (a: *void, b: *void) -> s32 #c_call {
    x := (cast(*s32) a).*;
    y := (cast(*s32) b).*;

    if x < y return -1;
    if x > y return 1;

    return 0;
}

// No hidden context: a #c_call procedure reaches Jai code only through push_context.
native_counter := 0;

native_bump :: () {
    native_counter += 1;
}

from_c_with_context :: () #c_call {
    new_context: #Context;
    push_context new_context {
        native_bump();
    }
}

main :: () {
    // A foreign procedure runs the C implementation.
    assert(strlen("hello".data) == 5);
    assert(strlen_shipped("hello".data) == 5);
    assert(llabs(-7) == 7 && llabs(9) == 9);

    // A #c_call procedure is passed as a callback and called back from C.
    values := s32.[5, 3, 9, 1, 7];

    qsort(values.data, 5, 4, compare_ints);
    assert(values[0] == 1 && values[1] == 3 && values[2] == 5 && values[3] == 7 && values[4] == 9);

    // It can also be called directly, and held in a variable of a #c_call procedure type.
    callback: (*void, *void) -> s32 #c_call = compare_ints;
    a: s32 = 2;
    b: s32 = 3;

    assert(callback(*a, *b) == -1 && callback(*b, *a) == 1 && callback(*a, *a) == 0);

    // push_context lets C-called code run native procedures.
    from_c_with_context();
    from_c_with_context();
    assert(native_counter == 2);

    // A procedure type prints with its #c_call marker.
    assert(contains(tprint("%", type_of(compare_ints)), "#c_call"));
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["host libc for compile-time foreign calls"]
