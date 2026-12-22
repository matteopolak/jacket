#scope_file

#import "Basic";
#import "Objective_C";

#scope_export

// Loads the Objective_C classes Metal needs. Call it once before the first Metal call.
//
// ```jai,only(macos) no_run
// init_metal();
// device := MTLCreateSystemDefaultDevice();
// ```
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 1:39:33]
init_metal :: () {
    init_objective_c();
    assert(objc_getClass("MTLTextureDescriptor") != null, "Metal.framework did not load");
}
