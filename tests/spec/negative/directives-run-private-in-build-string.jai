// directives-run.md, "Multiple directives": a build string made by a `#run` is a file of its own, which
// does not see the `#scope_file` declarations of the file that held the `#run`.
#import "Compiler";

main :: () {
    uses_private();
}

#scope_file
private_value :: 3;

#run add_build_string("uses_private :: () -> int { return private_value; }", -1);

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `private_value`"
