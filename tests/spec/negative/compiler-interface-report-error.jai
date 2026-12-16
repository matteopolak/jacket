// `compiler_report` with its default mode reports an error and fails the build.
#import "Basic";
#import "Compiler";

#run compiler_report("custom failure");

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "custom failure"
