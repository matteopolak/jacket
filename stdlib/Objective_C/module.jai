// Bindings to the Objective-C runtime and Foundation types such as `NSString`, `NSRect` and
// `NSAutoreleasePool`, with helpers for describing Jai procedures to it.
//
// [selector] and [class] look up selectors and classes. [objc_func_encode] gives the type encoding of a method.

#assert OS == .MACOS || OS == .IOS, "Objective_C requires its documented native platform";

// `internal/bindings/objc-api` loads the declarations; the library's own code imports it too,
// so a project that ships its own `Objective_C` module never reaches the library internals.
using Declarations :: #import "internal/bindings/objc-api";
