// A misspelled identifier in build code is reported when the program is compiled.
#import "Basic";
#import "Compiler";

#run {
    options := get_build_optoins();
    set_build_options(options);
}

main :: () {
    print("unused\n");
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `get_build_optoins`"
