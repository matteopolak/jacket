// The Compiler module is only for code that runs at compile time: a call at run time stops the program.
#import "Basic";
#import "Compiler";

main :: () {
    compiler_report("too late", mode = .WARNING);
}

// test.mode: "fault"
// test.exit_code: 1
// test.error_contains: "`compiler_report` is a compiler primitive; it runs only at compile time"
