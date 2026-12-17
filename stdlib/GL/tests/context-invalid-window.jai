// test: skip_on(.ANDROID, .WASM, reason = "needs OpenGL, which has no wasm target")
GL :: #import "GL";
WT :: #import "Window_Type";

// Compile-only dependency reproducer. Never run with an invalid native window.
main :: () {
    GL.gl_create_context(WT.INVALID_WINDOW);
}

// Ours: GL context glue for an invalid window
//= exit 0
