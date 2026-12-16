#import "Basic";
#import "Compiler";

make :: (name: string, source: string) {
    w := compiler_create_workspace(name);
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    add_build_string(source, w);
}

#run {
    make("defines", "only_here :: 17; main :: () {}");
    make("uses", "main :: () { x := only_here; }");
}

main :: () {
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `only_here`"
// test.interpreter_only: true
