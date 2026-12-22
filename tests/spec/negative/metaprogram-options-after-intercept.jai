// Build options of a workspace are set before its messages are intercepted.
#import "Basic";
#import "Compiler";

#run {
    w := compiler_create_workspace("watched");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    compiler_begin_intercept(w);
    set_build_options(options, w);
}

main :: () {
    print("unused\n");
}

// test.mode: "check-fail"
// test.diagnostic_contains: "set_build_options: workspace `watched` is intercepted"
// test.interpreter_only: true
