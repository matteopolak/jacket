// Build_Options.array_bounds_check = .OFF turns the index check off for the program a workspace
// writes: `main` reads past a view's count, which would stop it with the check on (see
// tests/corpus/negative/rule-ptr-13.jai). Compile-time code keeps the check
// (crates/jaic-cli/tests/build_profile.rs).
#import "Basic";
#import "Compiler";

#run {
    options := get_build_options();
    options.array_bounds_check = .OFF;
    set_build_options(options);
}

main :: () {
    backing := int.[4, 5, 6];
    view: [] int = backing;
    view.count = 1;
    index := 2;

    assert(view[index] == 6);
    print("ok\n");
}
// Cites: [@jblow-stream-2019-09-04-compiler-pro-gramming-important-safety-features, 2:04:14], [@jblow-stream-2022-07-11-bananas-resurrection, 3:11:06]
