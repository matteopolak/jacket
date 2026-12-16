#import "Basic";

a_thing: u8;
a_thing = 5;

main :: () {
}

// test.mode: "check-fail"
// test.diagnostic_contains: "this statement is not allowed at file scope"
