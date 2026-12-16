#import "Basic";

libc :: #system_library "libc";
main :: () #foreign libc;

// test.mode: "check-fail"
// test.diagnostic_contains: "`main` must have a body"
