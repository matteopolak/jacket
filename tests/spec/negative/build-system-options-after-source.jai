// Build options of a workspace cannot change once source has been added to it.
#import "Basic";
#import "Compiler";

#run {
    w := compiler_create_workspace("late options");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    add_build_string("main :: () {}", w);
    options.output_executable_name = "late";
    set_build_options(options, w);
}

main :: () {
    print("unused\n");
}
