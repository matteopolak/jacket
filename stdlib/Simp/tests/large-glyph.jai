// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs OpenGL, which has no binding for Android, iOS or wasm") serial
// Ours: a glyph taller or wider than an atlas page gets a page of its own size
#import "Basic";
#import "Window_Creation";
#import "Simp";

main :: () {
    window := create_window(300, 200, "large glyph");

    set_render_target(window);

    font := load_font("", tprint("%/internal/fonts/NotoSans-Regular.ttf", STDLIB), 1500);

    assert(font != null);
    width := prepare_text(font, "Wg");

    assert(width > 1500, "width %", width);
    draw_prepared_text(font, 0, 0, .{ 1, 1, 1, 1 });
    swap_buffers(window);

    // Pages smaller than the default ones grow the same way.
    init_fonts(64, 64);
    small := load_font("", tprint("%/internal/fonts/NotoSans-Regular.ttf", STDLIB), 120);

    assert(prepare_text(small, "W") > 64);
    draw_prepared_text(small, 0, 0, .{ 1, 1, 1, 1 });
    swap_buffers(window);
    print("ok\n");
}

STDLIB :: #run get_stdlib();

get_stdlib :: () -> string {
    file := #file;
    return .{ file.count - "/Simp/tests/large-glyph.jai".count, file.data };
}

//= stdout
//| ok
//= exit 0
