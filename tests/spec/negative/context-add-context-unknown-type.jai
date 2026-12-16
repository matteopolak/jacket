// A member added to the context needs a type the program defines.
#import "Basic";

#add_context report: Missing_Type;

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `Missing_Type`"
