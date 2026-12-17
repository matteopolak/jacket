// test: only(.MACOS)
#import "Basic";
Cocoa_Window :: #import "internal/window/cocoa";
Objc_Api :: #import "internal/bindings/objc-api";

main :: () {
    pool := Cocoa_Window.autorelease_pool();

    defer Cocoa_Window.release(pool);
    rect := Objc_Api.NSRect.{ .{ 12, 34 }, .{ 56, 78 } };
    value := Cocoa_Window.argument_result_message(Objc_Api.objc_getClass("NSValue"), "valueWithRect:", rect, *void);
    result := Cocoa_Window.argument_result_message(value, "rectValue", cast(*void) null, Objc_Api.NSRect);

    assert(result.origin.x == 12 && result.origin.y == 34);
    assert(result.size.width == 56 && result.size.height == 78);
}

// Ours: macOS window glue
//= exit 0
