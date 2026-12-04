// Bindings to Metal, Apple's GPU API. Metal's types are Objective-C classes used through `Objective_C`.
//
// `MTLCreateSystemDefaultDevice` returns the system's default GPU device.

#assert OS == .MACOS || OS == .IOS, "Metal requires its documented native platform";

#load "declarations.jai";
#load "wrappers.jai";
