// Bindings to OpenGL ES 2.0 on Android: the entry points of the NDK's `GLES2/gl2.h` and the extensions of `gl2ext.h`.
//
// A context comes from `Android/EGL` (`egl_create_context` makes an ES 2 context on the app's window); draw with these
// procedures while it is current, then show the frame with `eglSwapBuffers`.

#assert OS == .ANDROID, "Android/GLES requires its documented native platform";

#load "declarations.jai";
