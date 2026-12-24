// test: skip_on(.ANDROID, .IOS, .WASM, reason = "Window_Creation makes no windows on Android, iOS or wasm") serial
// Ours: a window can close with a pixel read pending, and the read still finishes from another window
#import "Basic";
#import "Window_Creation";
#import "Simp";
Desktop :: #import "Extensions/Desktop";

main :: () {
    first := create_window(100, 100, "first");
    second := create_window(100, 100, "second");

    set_render_target(first);
    target := texture_create_render_target(4, 4, .RGBA8);

    set_render_target(*target);
    clear_render_target(1, 0, 0, 1);
    reader := pixel_read_begin(*target, .RGBA8);

    Desktop.close_window(first);
    print("closed\n");
    set_render_target(second);
    while !pixel_read_is_done(reader) sleep_milliseconds(1);

    bitmap := pixel_read_end(reader);

    print("got % %\n", bitmap.width, bitmap.data[0]);
}

//= stdout
//| closed
//| got 4 255
//= exit 0
