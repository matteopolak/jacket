// test: skip_on(.WASM, reason = "rpmalloc has no wasm build")
// Freeing a null pointer does nothing, also before the allocator is initialized.
// Ours: freeing null before initialization
#import "Basic";
R :: #import "rpmalloc";

main :: () {
    R.rpfree(null);
    print("ok\n");
}

//= stdout
//| ok
