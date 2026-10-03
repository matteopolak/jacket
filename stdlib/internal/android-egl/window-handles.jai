// The EGL handles that make up an OpenGL ES context drawing to one native window. Each is the opaque pointer the EGL header declares.
Egl_Window_Handles :: struct {
    display: *void;
    context_: *void;
    surface: *void;
    config: *void;
}
