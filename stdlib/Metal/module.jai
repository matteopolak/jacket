// Metal, Apple's GPU API, on macOS and iOS. Its types are Objective-C classes used through `Objective_C`.
//
// The declarations are `Extensions/Bindings/Metal`, which jacket generates from Apple's metal-cpp headers
// (docs/tools/recipes.md). This module adds the functions and constants of Metal's own headers that metal-cpp leaves out.
// The properties of `CAMetalLayer` that metal-cpp leaves out are procedures here: `setPresentsWithTransaction(layer, YES)`.
//
// `MTLCreateSystemDefaultDevice` returns the system's default GPU device.
//
// Format sources: [@spec-apple-metal]

#assert OS == .MACOS || OS == .IOS, "Metal requires its documented native platform";

#if OS == .MACOS || OS == .IOS {
    using Bindings :: #import "Extensions/Bindings/Metal";

    #load "wrappers.jai";
    #load "makers.jai";
    #load "layer.jai";
}
