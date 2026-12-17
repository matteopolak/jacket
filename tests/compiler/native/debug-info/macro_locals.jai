// Debug information inside macro expansions (crates/jaic-cli/tests/debug_info.rs). Keep line numbers stable.
#import "Basic";

report :: (caller := #scope_caller) #expand {
    mine := 7;
    print("depth % in % %\n", caller.depth, caller.label, mine);  // line 6
}

first_level :: () {
    depth := 1;
    label := "first";
    report();
}

main :: () { first_level(); }
// Ours: the debug information jaic emits
