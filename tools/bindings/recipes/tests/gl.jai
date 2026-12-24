// Run by tools/bindings/recipe_tests.py for each tested version of the `gl` recipe.
// It makes no context, so it calls only what needs none.

#import "Basic";
GL :: #import "Extensions/Bindings/GL";

main :: () {
    procedures: GL.Core_Procedures;

    assert(!procedures.glCreateShader && !procedures.GL_VERSION_4_6);
    #assert !#exists(GL.Core_Procedures.glBlendBarrierNV);
    #assert #exists(GL.All_Procedures.glBlendBarrierNV);
    #assert GL.GL_COLOR_BUFFER_BIT == 0x4000 && GL.GL_TEXTURE_MAX_ANISOTROPY == 0x84FE;
    #assert size_of(GL.GLintptr) == size_of(*void) && size_of(GL.GLboolean) == 1;

    // In the system's library. macOS crashes in any call without a context; the others answer.
    get_error := GL.Core_Procedures.glGetError;

    assert(get_error != null);
    #if OS != .MACOS get_error();
    print("ok\n");
}
