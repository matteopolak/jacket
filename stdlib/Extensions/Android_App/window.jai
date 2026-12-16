// Returns the app's window without waiting: null before the system makes one and after it takes it away (the app was
// sent to the background, or is closing). The window is the app's only until the system takes it, so do not keep the
// pointer across a frame in which the app could have lost the window.
//
// ```jai,no_run,only(android)
// #import "Basic";
// Android :: #import "Android"()(DEFINE_ANDROID_MAIN_AND_CALL_THIS = app_main);
// #import "Extensions/Android_App";
//
// // The program needs a `main` to be built as an example; the app starts in `app_main`.
// main :: () {}
//
// app_main :: () {
//     window := current_window();
//
//     if window {
//         height := Android.ANativeWindow_getHeight(window);
//         assert(height >= 0);
//     }
// }
// ```
current_window :: () -> *Android.ANativeWindow {
    app := Android.android_app_state();

    pthread_mutex_lock(*app.mutex);
    window := app.window;
    pthread_mutex_unlock(*app.mutex);

    return window;
}

// Waits until the app has a window and returns it, or returns null when the activity is being destroyed first. It
// blocks the app's thread, so call it before the app's loop starts and not from a frame.
//
// ```jai,no_run,only(android)
// #import "Basic";
// Android :: #import "Android"()(DEFINE_ANDROID_MAIN_AND_CALL_THIS = app_main);
// #import "Extensions/Android_App";
//
// // The program needs a `main` to be built as an example; the app starts in `app_main`.
// main :: () {}
//
// app_main :: () {
//     window := wait_for_window();
//     if !window return;  // The user left before the window came.
//
//     width := Android.ANativeWindow_getWidth(window);
//     assert(width > 0);
// }
// ```
wait_for_window :: () -> *Android.ANativeWindow {
    app := Android.android_app_state();

    pthread_mutex_lock(*app.mutex);
    while app.window == null && app.destroyRequested == 0 pthread_cond_wait(*app.cond, *app.mutex);

    window := app.window;
    pthread_mutex_unlock(*app.mutex);

    return window;
}
