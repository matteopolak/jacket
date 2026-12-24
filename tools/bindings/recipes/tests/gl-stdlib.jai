// The standard library's `GL` is the version the project adds, not the default one.

#import "Basic";
#import "GL";
Bound :: #import "Extensions/Bindings/GL/Core";

main :: () {
    #assert GL_GLEXT_VERSION == Bound.GL_GLEXT_VERSION;
    #assert type_of(gl) == Bound.Core_Procedures;

    assert(!gl.glCreateShader && !gl.GL_VERSION_4_6);
    print("GL_GLEXT_VERSION %\nok\n", GL_GLEXT_VERSION);
}
