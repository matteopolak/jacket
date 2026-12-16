// A signature with no body is not a procedure declaration; a procedure type is written with `#type`.
#import "Basic";

is_left_handed :: (r: int) -> bool;

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "a procedure type needs `#type`"
