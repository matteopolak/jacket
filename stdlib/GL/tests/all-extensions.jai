// test: skip_on(.WASM, .ANDROID, .IOS, reason = "GL has no binding for wasm, Android or iOS")
#import "Basic";
#import "GL"(ENABLE_ALL_EXTENSIONS = true);

main :: () {
    // A function of an extension that only the table of all of them has.
    assert(!gl.glDispatchComputeGroupSizeARB && !gl.GL_ARB_compute_variable_group_size);

    // The functions that every library has are in it too, and link to the library.
    clear := gl.glClear;

    assert(clear != null);
    print("ok\n");
}

// Ours: GL with every extension
//= exit 0
//= stdout
//| ok
