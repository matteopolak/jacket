// The smallest Android app that draws: it logs a line, clears the window to red with OpenGL ES and waits for the system
// to take the window away. Build it with `jacket build --target android`, install
// `target/out/android/debug/hello.apk`, and read the lines with `adb logcat -s jai`.
#import "Basic";
App :: #import "Extensions/Android_App"(MAIN = app_main);
Egl :: #import "Android/EGL";
Gles :: #import "Android/GLES";
Io :: #import "Extensions/Io";

app_main :: () {
    App.log_write(.INFO, "jai", "JAI_ANDROID_HELLO: hello from Jai");
    print("JAI_ANDROID_HELLO: and through print\n");

    // A file that is not there reports why, which reads the system's error number.
    Io.io_run(() {
        _, error := Io.read_file("/no/such/file");
        App.log_write(.INFO, "jai", tprint("JAI_ANDROID_ERRNO: %", error));
    });

    window := App.wait_for_window();
    if !window return;

    context_handles, _ := Egl.egl_create_context(window);
    if context_handles.surface == Egl.EGL_NO_SURFACE {
        App.log_write(.ERROR, "jai", "JAI_ANDROID_NO_CONTEXT");
        return;
    }

    // Draw until the system takes the window away, so a screenshot finds the frame on screen.
    drew := false;

    while App.current_window() {
        Gles.glClearColor(1.0, 0.0, 0.0, 1.0);
        Gles.glClear(Gles.GL_COLOR_BUFFER_BIT);
        Egl.eglSwapBuffers(context_handles.display, context_handles.surface);

        if !drew {
            drew = true;
            App.log_write(.INFO, "jai", "JAI_ANDROID_DREW");
        }

        sleep_milliseconds(16);
    }
}
