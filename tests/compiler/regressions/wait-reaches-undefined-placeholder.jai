// Code that waits for compiler messages may reach a body that needs a placeholder only the code
// itself defines, once it runs: waiting does not wait for that body.
#import "Basic";
#import "Compiler";

#placeholder Filler;
FILLER_SCOPE :: #code Filler;

later :: () -> s64 {
    #insert Filler;
}

define :: () -> s64 {
    add_build_string("Filler :: #code { return 7; };", -1, FILLER_SCOPE);

    return later();
}

#run {
    w := compiler_create_workspace("child");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);

    compiler_begin_intercept(w);
    add_build_string("main :: () {}", w);

    while true {
        message := compiler_wait_for_message();

        if message.kind == .COMPLETE break;
    }

    compiler_end_intercept(w);
    assert(define() == 7);
}

main :: () {}
// Ours: the order in which a compile-time run asks the compiler for bodies.

// test.interpreter_only: true
