#import "Basic";

libc :: #system_library "libc";
divide :: (a: s32, b: s32) -> s32, s32 #foreign libc;

main :: () {
    q, r := divide(7, 2);
    print("% %\n", q, r);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "foreign procedure `divide` returns 2 values, but the C calling convention returns one"
