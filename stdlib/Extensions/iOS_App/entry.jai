// The program's entry point. `main` makes the class UIKit calls once the app has launched, then gives UIKit the main
// thread: `UIApplicationMain` runs the app's run loop and does not return.
//
// The app has two classes UIKit calls: `JaiAppDelegate`, which says the app launched, and `JaiSceneDelegate`, which
// UIKit makes for the app's window scene (an app built with a current SDK must have one). The scene's callback makes
// the window, a view controller, and a Metal layer in the controller's view, then starts a thread that runs `MAIN`. What the thread knows
// lives in `app`: the layer, set before the thread starts. When `MAIN` returns the app exits.

#scope_module

// The state UIKit's callback leaves for the app's thread. There is one app per process.
App_State :: struct {
    layer: *void;
    window: *void;
    controller: *void;
    thread: pthread_t;
}

app: App_State;

#scope_file

Objc_Api :: #import "Objective_C";
System_Output :: #import "internal/runtime/system-log-output";
#import "internal/libc";

// The temporary storage of the app's thread.
app_temporary_memory: [1048576] u8;

APP_THREAD_STACK_BYTES :: 4 * 1024 * 1024;

#scope_export

// The program's entry point: it gives UIKit the main thread. `MAIN` runs on another thread once the window is up.
main :: () {
    make_class("JaiAppDelegate", "UIApplicationDelegate", "application:didFinishLaunchingWithOptions:", "c@:@@", cast(Objc_Api.IMP) launched);
    make_class("JaiSceneDelegate", "UIWindowSceneDelegate", "scene:willConnectToSession:options:", "v@:@@@", cast(Objc_Api.IMP) scene_connecting);

    // The process's own name and no arguments of its own: UIKit reads them for its logging.
    name := "jai";
    argv: [2] *u8;

    argv[0] = name.data;

    application_main := cast(Application_Main) dlsym(RTLD_DEFAULT, "UIApplicationMain");

    assert(application_main != null, "UIKit has no UIApplicationMain");
    application_main(1, argv.data, null, make_string("JaiAppDelegate"));
}

#scope_file

Application_Main :: #type (argc: s32, argv: **u8, principal: *void, delegate: *void) -> s32 #c_call;

// A class named `name` whose superclass is `UIResponder`, that conforms to `protocol` (UIKit checks) and answers one
// message, which `implementation` does.
make_class :: (name: string, protocol: string, message: string, types: *u8, implementation: Objc_Api.IMP) {
    class := Objc_Api.objc_allocateClassPair(cast(Objc_Api.Class) class_named("UIResponder"), name, 0);

    assert(class != null, "UIKit is not loaded, or the class exists already");
    assert(Objc_Api.class_addMethod(class, Objc_Api.selector(message), implementation, types), "the class could not take its method");
    assert(Objc_Api.class_addProtocol(class, Objc_Api.objc_getProtocol(protocol)), "the class could not take its protocol");
    Objc_Api.objc_finalize_class(class);
}

// UIKit calls this on the main thread when the app has launched. The window is made when the scene connects.
launched :: (self: *void, selector: *void, application: *void, options: *void) -> s8 #c_call {
    return 1;
}

// UIKit calls this on the main thread when the app's window scene connects: make the window with a Metal layer in it,
// then start the app's thread.
scene_connecting :: (self: *void, selector: *void, scene: *void, session: *void, options: *void) #c_call {
    // The scene's window is as big as the scene, which is the screen for an app with one window.
    window := message_with(message(class_named("UIWindow"), "alloc"), "initWithWindowScene:", scene);
    controller := message(message(class_named("UIViewController"), "alloc"), "init");

    message_with(window, "setRootViewController:", controller);

    bounds := get_rect(window, "bounds");
    scale := get_double(message(class_named("UIScreen"), "mainScreen"), "scale");
    view := message(controller, "view");
    layer := message(class_named("CAMetalLayer"), "layer");

    set_rect(layer, "setFrame:", bounds);
    set_double(layer, "setContentsScale:", scale);
    set_size(layer, "setDrawableSize:", Size.{ bounds.width * scale, bounds.height * scale });
    message_with(message(view, "layer"), "addSublayer:", layer);
    message(window, "makeKeyAndVisible");

    app.window = window;
    app.controller = controller;
    app.layer = layer;

    attributes: pthread_attr_t;

    pthread_attr_init(*attributes);
    pthread_attr_setstacksize(*attributes, APP_THREAD_STACK_BYTES);

    started := pthread_create(*app.thread, *attributes, app_thread, null);

    pthread_attr_destroy(*attributes);

    if started != 0 {
        // The app has no thread to run in, so there is nothing to show: say why and end the process.
        reason := "Extensions/iOS_App: the app's thread did not start\n";

        c_write(2, reason.data, cast(u64) reason.count);
        c_exit(1);
    }
}

app_thread :: (data: *void) -> *void #c_call {
    storage: Temporary_Storage;
    ctx: #Context;

    set_initial_data(*storage, app_temporary_memory.count, app_temporary_memory.data);
    ctx.temporary_storage = *storage;

    push_context ctx {
        MAIN();

        // The app's procedure returned: write what it left unwritten, and end the process (an iOS app has no way to
        // close itself, and UIKit's run loop would go on without a thread to run).
        System_Output.flush(true);
    }

    c_exit(0);

    return null;
}
