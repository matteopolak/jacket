// workspaces.md, "Build options and output type": another workspace's options are set before source is added to it.
#import "Compiler";

#run {
    w := compiler_create_workspace("late options");
    add_build_string("main :: () {}", w);
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
}

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "already has source; set its build options before adding any"
// test.interpreter_only: true
