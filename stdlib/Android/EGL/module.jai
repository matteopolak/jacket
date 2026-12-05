// Bindings to EGL on Android, with helpers that set up an OpenGL ES 2 context on a native window.
//
// [egl_create_context] chooses a configuration, creates the context and a window surface, and returns the handles.

#assert OS == .ANDROID, "Android/EGL requires its documented native platform";

#load "declarations.jai";
#load "handles.jai";
#load "wrappers.jai";
