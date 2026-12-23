// The executable name is a file name: the folder goes in `output_path`.
#import "Basic";
#import "Compiler";

#run {
    w := compiler_create_workspace("named");
    options := get_build_options(w);
    options.output_executable_name = "build/app";
    set_build_options(options, w);
}

main :: () {
    print("unused\n");
}

// test.mode: "check-fail"
// test.diagnostic_contains: "output_executable_name is a file name"
// test.interpreter_only: true
