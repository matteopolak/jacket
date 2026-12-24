// A procedure whose only local is an empty struct still has an address for it.
#import "Basic";

Empty :: struct {}

make :: () -> Empty #no_context {
    result: Empty;
    return result;
}

call_make :: () #no_context {
    make();
}

main :: () {
    call_make();
    print("ok\n");
}
// Ours: jaic-direct's WebAssembly frames
