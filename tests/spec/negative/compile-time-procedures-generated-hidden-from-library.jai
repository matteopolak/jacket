// compile-time-procedures.md, "Generated functions": they are placed at application scope, which a
// library cannot see.
Library :: #import,file "../modules/Spec_Generated_User.jai";

#run add_build_string("generated_by_the_program :: () -> int { return 1; }", -1);
#import "Compiler";

main :: () {
    Library.use_generated();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `generated_by_the_program`"
