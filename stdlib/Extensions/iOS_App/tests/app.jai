// test: only(.IOS) check_only
// Type-checks the whole module for iOS: the entry point, the window and the log. Running it needs a simulator or a
// device; the hello sample does that (`jacket test --os ios` and `.github/workflows/ios.yml`). `jacket test --os ios`
// picks this file up on any machine; without `--os ios` it is left out, as the module builds only for iOS.
#import "Basic";
#import "Extensions/iOS_App"(MAIN = app_main);

app_main :: () {
    log_write(.INFO, "jai", "starting");

    layer := metal_layer();
    if !layer return;

    size := drawable_size();

    assert(size.width > 0 && size.height > 0);
    log_write(.DEFAULT, "jai", tprint("% by % pixels", size.width, size.height));
}

//= exit 0
