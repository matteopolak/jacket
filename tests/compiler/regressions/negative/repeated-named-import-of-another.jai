// Two instances of a module cannot share a name.
#load "repeated-named-import/first.jai";
#load "repeated-named-import/second.jai";

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "`Shapes` is already declared in this scope"
// Ours: the parameters differ, so the two imports name different instances
