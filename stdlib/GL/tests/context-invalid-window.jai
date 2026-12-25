// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs OpenGL, which has no binding for Android, iOS or wasm")
GL :: #import "GL";
WT :: #import "Window_Type";

// Compile-only dependency reproducer. Never run with an invalid native window.
main :: () {
    GL.gl_create_context(WT.INVALID_WINDOW);
}

// Ours: GL context glue for an invalid window
//= exit 0
