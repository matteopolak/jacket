#import "Basic";

libc :: #system_library "libc";
qsort :: (base: *void, count: u64, size: u64, compare: (*void, *void) -> s32 #c_call) #foreign libc;

native_compare :: (a: *void, b: *void) -> s32 {
    return 0;
}

main :: () {
    values := s32.[2, 1];
    qsort(values.data, 2, 4, native_compare);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "no overload matches the procedure type `(*void, *void) -> s32 #c_call`"
