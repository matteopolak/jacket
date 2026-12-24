// test: only(.WASM)
// Standard input says it is not available on wasm.
#import "Basic";
F :: #import "Extensions/File";

main :: () {
    input, failure := F.standard_input();

    assert(failure.error == .UNSUPPORTED && !F.is_open(input));
    print("%\n", F.describe(failure));
}

//= stdout
//| UNSUPPORTED
