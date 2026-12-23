// `.ERROR_CONTINUABLE` fails the build and lets the reporting code go on: the report after it
// is made too.
#import "Basic";
#import "Compiler";

#run {
    compiler_report("first problem", mode = .ERROR_CONTINUABLE);
    compiler_report("second problem");
}

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "second problem"
