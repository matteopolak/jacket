// A library has one signature for a procedure.

libc :: #system_library "libc";
abs :: (x: $T) -> T #foreign libc;

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "a `#foreign` procedure cannot be polymorphic"
