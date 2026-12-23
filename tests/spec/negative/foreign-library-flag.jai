// A library directive takes only the flags it knows.
libc :: #system_library,nonsense "c";

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "`#system_library` has no flag `nonsense`"
