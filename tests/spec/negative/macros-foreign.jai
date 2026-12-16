// Declaring a macro `#foreign` is an error.
#import "Basic";

mac :: (x: int) #expand #foreign;

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "macro"
