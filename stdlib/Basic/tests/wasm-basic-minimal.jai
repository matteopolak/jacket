#import "Basic";

main :: () {
    assert(sprint("%", 42) == "42");
    print("ok\n");
}

// Ours: the wasm target glue of jaic
//= stdout
//| ok
//= stderr
