// The window the app draws in: a view as big as the screen with a `CAMetalLayer` in it. UIKit makes both before it
// starts the app's thread, so the layer is there from the first line of `MAIN`.

// The `CAMetalLayer` that fills the screen, or null before UIKit has launched the app. Give it a device with
// `setDevice`, then draw into the `nextDrawable` it returns (`Metal` has the methods of both).
//
// ```jai,no_run,only(ios)
// #import "Basic";
// Metal :: #import "Metal";
// #import "Extensions/iOS_App"(MAIN = app_main);
//
// // An example needs a `main` of its own to build; an app that imports the module as above gets the module's.
// main :: () {}
//
// app_main :: () {
//     layer := cast(*Metal.CAMetalLayer) metal_layer();
//     device := cast(*Metal.MTLDevice) Metal.MTLCreateSystemDefaultDevice();
//
//     Metal.CAMetalLayer.setDevice(layer, device);
// }
// ```
metal_layer :: () -> *void {
    return app.layer;
}

// The size of the layer's drawables in pixels: the screen's size in points times its scale. It is zero before UIKit has
// launched the app.
drawable_size :: () -> Size {
    if !app.layer return .{};

    return get_size(app.layer, "drawableSize");
}
