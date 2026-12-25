// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs OpenGL, which has no binding for Android, iOS or wasm") serial
// Simp's OpenGL backend in a real window: triangles, fans, textured quads and text drawn into a render-target texture are read back and checked pixel by pixel;
// the window itself is prepared, cleared, presented and remeasured. Fonts come from the operating system (no font ships with
// the repository); without one the text part is left out. Needs OpenGL 3.3 (Windows CI runners
// lack it) and a display (Linux CI runs Xvfb with Mesa); wasm has neither (see the skip list).
#import "Basic";
#import "Math";

#import "Window_Creation";
#import "Input";
#import "File";
#import "File_Utilities";
#import "Simp";

SIZE :: 32;

// OpenGL stores the bottom row first; this puts the top row first.
flip_rows :: (bitmap: *Bitmap) {
    for top: 0..bitmap.height / 2 - 1 {
        if bitmap.height < 2 break;

        bottom := bitmap.height - 1 - top;

        for column: 0..bitmap.stride - 1 {
            a := *bitmap.data[top * bitmap.stride + column];
            b := *bitmap.data[bottom * bitmap.stride + column];

            a.*, b.* = b.*, a.*;
        }
    }
}

// Reads the target back as RGBA8, top row first, once the pending geometry is drawn.
read_target :: (target: *Texture) -> Bitmap {
    immediate_flush();
    reader := pixel_read_begin(target, .RGBA8);

    assert(reader != null, "pixel_read_begin failed");

    for 1..1000 {
        if pixel_read_is_done(reader) break;
        sleep_milliseconds(1);
    }

    bitmap := pixel_read_end(reader);

    flip_rows(*bitmap);

    return bitmap;
}

pixel :: (bitmap: *Bitmap, x: int, y: int) -> [4] u8 {
    p := bitmap.data.data + y * bitmap.stride + x * 4;
    return .[p[0], p[1], p[2], p[3]];
}

// Within a little of the expected color: drivers may round differently.
rgb_near :: (bitmap: *Bitmap, x: int, y: int, r: int, g: int, b: int) -> bool {
    p := pixel(bitmap, x, y);
    return abs(p[0] - r) <= 3 && abs(p[1] - g) <= 3 && abs(p[2] - b) <= 3;
}

lit_count :: (bitmap: *Bitmap, channel := 0) -> int {
    count := 0;
    for y: 0..bitmap.height - 1 for x : 0..bitmap.width - 1 if pixel(bitmap, x, y)[channel] > 32 count += 1;
    return count;
}

main :: () {
    window := create_window(160, 120, "jaic simp gl test");

    assert(cast(u64) window != 0, "create_window failed");

    for 1..10 {
        update_window_events();
        sleep_milliseconds(5);
    }

    granted := prepare_window(window, 0);

    assert(granted >= 0, "prepare_window granted % samples", granted);
    set_render_target(window);
    width, height := get_render_dimensions(window);

    assert(width > 0 && height > 0, "window renders at % x %", width, height);
    update_window(window);
    clear_render_target(0.1, 0.2, 0.3, 1);
    set_shader_for_color();
    immediate_quad(0, 0, 10, 10, .{ 1, 1, 0, 1 });
    swap_buffers(window);

    #if OS == .MACOS {}

    target := texture_create_render_target(SIZE, SIZE, .RGBA8);

    assert(target.width == SIZE && target.height == SIZE, "texture_create_render_target gave % x %", target.width, target.height);
    shapes(*target);
    images(*target);
    text(*target);

    set_render_target(window);
    clear_render_target(0, 0, 0, 1);
    swap_buffers(window, vsync = false);
    texture_destroy(*target);
    print("ok\n");
}

shapes :: (target: *Texture) {
    set_render_target(target, .LEFT_HANDED);

    set_shader_for_color();
    clear_render_target(0, 0, 0, 1);
    immediate_begin();
    immediate_triangle(.{ 0, 0, 0 }, .{ 16, 0, 0 }, .{ 0, 16, 0 }, .{ 1, 0, 0, 1 }, .{ 1, 0, 0, 1 }, .{ 1, 0, 0, 1 });
    immediate_triangle(.{ 32, 32, 0 }, .{ 16, 32, 0 }, .{ 32, 16, 0 }, .{ 0, 1, 0, 1 }, .{ 0, 1, 0, 1 }, .{ 0, 1, 0, 1 });
    image := read_target(target);

    assert(rgb_near(*image, 2, 2, 255, 0, 0), "red triangle (top-left): %", pixel(*image, 2, 2));
    assert(rgb_near(*image, 29, 29, 0, 255, 0), "green triangle (bottom-right): %", pixel(*image, 29, 29));
    assert(rgb_near(*image, 29, 2, 0, 0, 0) && rgb_near(*image, 16, 16, 0, 0, 0), "triangles drew outside themselves");
    deinit(*image);

    clear_render_target(0, 0, 0, 1);
    square := Vector2.[.{ 8, 8 }, .{ 24, 8 }, .{ 24, 24 }, .{ 8, 24 }, .{ 8, 8 }];

    blue := Vector4.{ 0, 0, 1, 1 };

    immediate_begin();

    for 0..square.count - 2 {
        immediate_triangle(.{ 16, 16, 0 }, .{ square[it].x, square[it].y, 0 }, .{ square[it + 1].x, square[it + 1].y, 0 }, blue, blue, blue);
    }

    image = read_target(target);
    assert(rgb_near(*image, 10, 10, 0, 0, 255) && rgb_near(*image, 22, 20, 0, 0, 255), "fan interior: %", pixel(*image, 10, 10));
    assert(rgb_near(*image, 4, 4, 0, 0, 0) && rgb_near(*image, 27, 16, 0, 0, 0), "fan spilled outside its square");
    deinit(*image);

    // Scissor: only the inside of the box changes.
    set_scissor(0, 0, 8, 8);
    immediate_quad(0, 0, SIZE, SIZE, .{ 1, 1, 1, 1 });
    clear_scissor();
    image = read_target(target);
    assert(rgb_near(*image, 3, 3, 255, 255, 255) && rgb_near(*image, 12, 12, 0, 0, 255), "scissored quad: % %", pixel(*image, 3, 3), pixel(*image, 12, 12));
    deinit(*image);

    // Nothing bound: the texture is refused, and the reset drops the shader.
    immediate_reset();
    immediate_set_texture(null);
}

images :: (target: *Texture) {
    texels: Bitmap;

    bitmap_alloc(*texels, 2, 2, .RGBA8);
    colors := u8.[255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255];

    memcpy(texels.data.data, colors.data, 16);
    sprite: Texture;

    assert(texture_load_from_bitmap(*sprite, *texels), "texture_load_from_bitmap failed");
    set_render_target(target, .LEFT_HANDED);
    clear_render_target(0, 0, 0, 1);
    set_shader_for_images(*sprite);
    immediate_quad(0, 0, SIZE, SIZE, .{ 1, 1, 1, 1 });
    image := read_target(target);

    assert(rgb_near(*image, 4, 4, 255, 0, 0) && rgb_near(*image, 27, 4, 0, 255, 0), "top texels: % %", pixel(*image, 4, 4), pixel(*image, 27, 4));
    assert(rgb_near(*image, 4, 27, 0, 0, 255) && rgb_near(*image, 27, 27, 255, 255, 255), "bottom texels: % %", pixel(*image, 4, 27), pixel(*image, 27, 27));
    deinit(*image);

    // The same image through a PNG file and memory (stb_image).
    make_directory_if_it_does_not_exist(".scratch");
    make_directory_if_it_does_not_exist(".scratch/simp-gl-render-readback");
    png := ".scratch/simp-gl-render-readback/texels.png";

    assert(bitmap_save(*texels, png, true), "bitmap_save failed");
    from_file: Texture;

    assert(texture_load_from_file(*from_file, png), "texture_load_from_file failed");
    bytes, read := read_entire_file(png);

    assert(read);
    from_memory: Texture;

    assert(texture_load_from_memory(*from_memory, cast([] u8) bytes), "texture_load_from_memory failed");
    assert(from_file.width == 2 && from_memory.height == 2);
    clear_render_target(0, 0, 0, 1);
    set_shader_for_images(*from_file);
    immediate_quad(0, 0, SIZE, SIZE, .{ 1, 1, 1, 1 });
    image = read_target(target);
    assert(rgb_near(*image, 27, 27, 255, 255, 255) && rgb_near(*image, 4, 27, 0, 0, 255), "texture from file: % %", pixel(*image, 27, 27), pixel(*image, 4, 27));
    deinit(*image);
    file_delete(png);
    free(bytes);
    texture_destroy(*from_file);
    texture_destroy(*from_memory);
    texture_destroy(*sprite);
    deinit(*texels);
}

FONT_CANDIDATES :: string.[
    "/System/Library/Fonts/Supplemental/Arial.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    "C:/Windows/Fonts/arial.ttf",
];

text :: (target: *Texture) {
    found := "";

    for FONT_CANDIDATES if file_exists(it) {
        found = it;
        break;
    }

    #if OS == .MACOS assert(found.count > 0, "macOS ships Arial");

    if !found {
        print("no system font found: text drawing not checked\n");
        return;
    }

    cut := found.count - 1;
    while found[cut] != #char "/" cut -= 1;

    font := get_font_at_size(string.{ cut, found.data }, string.{ found.count - cut - 1, found.data + cut + 1 }, 20);

    assert(font != null);

    set_render_target(target, .LEFT_HANDED);
    clear_render_target(0, 0, 0, 1);
    width := draw_text(font, 2, 22, "Hi", .{ 1, 1, 1, 1 });

    assert(width > 0);
    image := read_target(target);
    lit := lit_count(*image);

    assert(lit > 10, "text lit % pixels", lit);

    for y: 0..SIZE - 1 for x : 0..SIZE - 1 {
        if pixel(*image, x, y)[0] <= 32 continue;
        assert(x >= 1 && x <= 2 + width + 1, "text pixel at column % (width %)", x, width);
        assert(y >= 22 - 21 && y <= 22 + 6, "text pixel at row % (baseline 22)", y);
    }

    deinit(*image);

    release_font(font);
}

// Ours: Simp's GL backend readback
//= exit 0
