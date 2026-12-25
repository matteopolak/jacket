// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs OpenGL, which has no binding for Android, iOS or wasm") serial
// High-DPI drawing: the window reports its pixel scale, the viewport covers the whole framebuffer while
// the application keeps drawing in window units, and linear filtering blends a magnified texture.
#import "Basic";
#import "Window_Creation";
#import "Input";
#import "Simp";
GL :: #import "GL";
Scale :: #import "internal/window/pixel-scale";

main :: () {
    window := create_window(320, 240, "jaic pixel scale test");

    assert(cast(u64) window != 0, "create_window failed");

    for 1..10 {
        update_window_events();
        sleep_milliseconds(5);
    }

    prepare_window(window, 0);
    set_render_target(window, .LEFT_HANDED);

    scale := Scale.get_pixel_scale(window);
    width, height := get_render_dimensions(window);

    assert(scale >= 1);
    assert(width == 320 && height == 240, "render size %x%", width, height);
    framebuffer_scale := scale;

    #if OS != .MACOS framebuffer_scale = 1; // these native APIs already return pixels
    pixels_w := cast(s32) (width * framebuffer_scale + 0.5);
    pixels_h := cast(s32) (height * framebuffer_scale + 0.5);

    viewport: [4] s32;

    GL.gl.glGetIntegerv(GL.GL_VIEWPORT, viewport.data);
    assert(viewport[2] == pixels_w && viewport[3] == pixels_h, "the viewport must cover the framebuffer in pixels");

    set_scissor(10, 20, 30, 40);
    scissor: [4] s32;

    GL.gl.glGetIntegerv(GL.GL_SCISSOR_BOX, scissor.data);
    assert(scissor[0] == cast(s32) (10 * framebuffer_scale + 0.5));
    assert(scissor[1] == pixels_h - cast(s32) (40 * framebuffer_scale + 0.5));
    assert(scissor[2] == cast(s32) (20 * framebuffer_scale + 0.5));
    assert(scissor[3] == cast(s32) (20 * framebuffer_scale + 0.5));
    clear_scissor();

    // A 2x1 texture drawn eight times larger: linear filtering blends across the middle.
    bitmap: Bitmap;

    bitmap_alloc(*bitmap, 2, 1, .RGBA8);

    bitmap.data.data[0] = 255;
    bitmap.data.data[1] = 0;
    bitmap.data.data[2] = 0;
    bitmap.data.data[3] = 255;
    bitmap.data.data[4] = 0;
    bitmap.data.data[5] = 0;
    bitmap.data.data[6] = 255;
    bitmap.data.data[7] = 255;

    source: Texture;

    assert(texture_load_from_bitmap(*source, *bitmap));

    target := texture_create_render_target(16, 4, .RGBA8);

    {
        set_render_target(*target, .LEFT_HANDED);
        clear_render_target(0, 0, 0, 1);
        set_shader_for_images(*source);
        immediate_quad(.{ 0, 0 }, .{ 16, 0 }, .{ 16, 4 }, .{ 0, 4 }, .{ 1, 1, 1, 1 }, .{ 0, 0 }, .{ 1, 0 }, .{ 1, 1 }, .{ 0, 1 });
        immediate_flush();

        reader := pixel_read_begin(*target, .RGBA8);

        for 1..1000 {
            if pixel_read_is_done(reader) break;
            sleep_milliseconds(1);
        }

        result := pixel_read_end(reader);
        middle := result.data.data + result.stride + 7 * 4; // just left of the seam, on the second row from the bottom
        next := middle + 4;
        blended := (middle[2] > 20 && middle[0] > 20) || (next[2] > 20 && next[0] > 20);

        assert(blended, "linear filtering blends across the seam");
    }
}

// Cites: [@jblow-stream-2022-02-11-dangerous-nights-crew-florida-edition, 1:58:45], [@baileysostek/jaispritesheet, JaiSpritesheet/example/src/game.jai:29], [@jblow-stream-2023-07-12-treemap-viewer-part-3, 2:55:03]
//= exit 0
