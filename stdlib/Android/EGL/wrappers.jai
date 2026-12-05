#import "internal/android-egl/window-handles";

// Choose a real ES2 window configuration; report the actual native sample count.
// Sources: [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:06:32], [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:10:53], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:17:12]
egl_create_context :: (window: *ANativeWindow, wanted_msaa: s32 = 0) -> Egl_Window_Handles, chosen_msaa: s32 {
    info: Egl_Window_Handles;
    if !window || wanted_msaa < 0 return info, 0;

    info.display = eglGetDisplay(null);
    if info.display == EGL_NO_DISPLAY return info, 0;

    major, minor: EGLint;
    if eglInitialize(info.display, *major, *minor) == EGL_FALSE return info, 0;
    if eglBindAPI(EGL_OPENGL_ES_API) == EGL_FALSE return info, 0;

    samples := wanted_msaa;

    while true {
        attributes: [19] EGLint = .[EGL_SURFACE_TYPE, EGL_WINDOW_BIT,
            EGL_RENDERABLE_TYPE, EGL_OPENGL_ES2_BIT, EGL_RED_SIZE, 8,
            EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8, EGL_ALPHA_SIZE, 8,
            EGL_DEPTH_SIZE, 24, EGL_SAMPLE_BUFFERS, 0, EGL_SAMPLES, samples, EGL_NONE];
        if samples > 0 attributes[15] = 1;

        count: EGLint;
        if eglChooseConfig(info.display, attributes.data, *info.config, 1, *count) == EGL_FALSE return info, 0;
        if count != 0 && info.config != null break;
        if samples == 0 return info, 0;

        samples /= 2;
    }

    buffers, actual: EGLint;
    if eglGetConfigAttrib(info.display, info.config, EGL_SAMPLE_BUFFERS, *buffers) == EGL_FALSE return info, 0;
    if buffers != 0 && eglGetConfigAttrib(info.display, info.config, EGL_SAMPLES, *actual) == EGL_FALSE return info, 0;

    options: [3] EGLint = .[EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE];

    info.context_ = eglCreateContext(info.display, info.config, EGL_NO_CONTEXT, options.data);
    if info.context_ == EGL_NO_CONTEXT return info, 0;

    visual: EGLint;
    current := false;

    if eglGetConfigAttrib(info.display, info.config, EGL_NATIVE_VISUAL_ID, *visual) != EGL_FALSE && binding_window_geometry(window, 0, 0, visual) == 0 {
        surface := eglCreateWindowSurface(info.display, info.config, window, null);

        if surface != EGL_NO_SURFACE {
            current = eglMakeCurrent(info.display, surface, surface, info.context_) != EGL_FALSE;

            // A surface that cannot be destroyed stays in the result so the caller can retry.
            if current || eglDestroySurface(info.display, surface) == EGL_FALSE info.surface = surface;
        }
    }

    if !current {
        // Display initialization is shared by EGL clients, so only the context is released here.
        if eglDestroyContext(info.display, info.context_) != EGL_FALSE info.context_ = EGL_NO_CONTEXT;

        return info, 0;
    }

    return info, actual;
}

#scope_file
#import "Android";

binding_android :: #library,system "android"; @native(external)
// Official NDK C signature; the public Android facade's camera-context alias
// and enum spelling are not required by this private native operation.
binding_window_geometry :: (window: *ANativeWindow, width: s32, height: s32, format: s32) -> s32 #foreign binding_android "ANativeWindow_setBuffersGeometry";
