// test: only(.MACOS)
// Independent consumer reduction of the now-reviewed AppKit class identity.
AppKit :: #import "Objective_C/AppKit";
Same :: #import "Objective_C/AppKit";

same_context :: (value: *AppKit.NSOpenGLContext) -> *Same.NSOpenGLContext {
    return value;
}

main :: () {}

// Ours: checks our Objective-C and AppKit modules

//= exit 0
