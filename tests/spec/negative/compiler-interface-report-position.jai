// `compiler_report` with a file name, line and character reports at that position.
#import "Compiler";

#run compiler_report("notes.txt", 3, 5, "a problem in a data file");

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "notes.txt:3:5"
