// A small 2D renderer on OpenGL: coloured shapes, textures, text and render targets, drawn through
// immediate-mode calls.
//
// Make a window with `Window_Creation`, choose it with `set_render_target`, then each frame call
// `update_window`, `clear_render_target`, draw, and `swap_buffers`. Pick a shader first
// (`set_shader_for_color` or `set_shader_for_images`), then draw with `immediate_quad`, or send
// single corners with `immediate_vertex`. `load_font` and `draw_text` put text on screen. Textures come
// from `texture_load_from_file` or `texture_load_from_memory`.
//
// The default coordinate system has its origin at the bottom left with y growing up; pass
// `.LEFT_HANDED` to `set_render_target` for the top left with y growing down.
//
// ```jai,no_run
// #import "Window_Creation";
// #import "Input";
//
// window := create_window(800, 600, "simp");
// set_render_target(window);
// font := load_font("", "Roboto-Regular.ttf", 24);
//
// while true {
//     update_window_events();
//     for events_this_frame if it.type == .QUIT return;
//     update_window(window);
//
//     clear_render_target(0.1, 0.1, 0.15, 1);
//     set_shader_for_color();
//     immediate_quad(100, 100, 300, 200, .{ 0.9, 0.3, 0.2, 1 });
//     draw_text(font, 100, 300, "Hello");
//     swap_buffers(window);
// }
// ```

// test: skip_on(.WASM, .ANDROID, .IOS, reason = "needs OpenGL, which has no binding for wasm, Android or iOS")

#module_parameters (
    // The graphics API to draw with. `.NONE` draws nothing.
    // Sources: [@jblow-stream-2025-07-14-compiler-game-programming, 3:16:31], [@jblow-2023-05-15-treemap-viewer-part-4, 2:31:40]
    render_api := Render_API.OPENGL
)() {
    // The graphics API to draw with.
    // Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:11:34], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:09:54], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 0:16:14]
    Render_API :: enum u32 {
        NONE;
        SOFTWARE;
        OPENGL;
        METAL;
        NVN;
    }
}

#load "image-types.jai";
#load "loaded-font-types.jai";
#load "types.jai";
#load "platform-types.jai";
#load "images.jai";
#load "mipmaps.jai";
#load "image-codecs.jai";
#load "loaded-fonts.jai";
#load "../internal/rendering/glyph-atlas.jai";
#load "../internal/rendering/simp-support.jai";
#load "dynamic-fonts.jai";
#load "font-features.jai";

#if render_api == .OPENGL {
    #load "gl-textures.jai";
    #load "gl-shaders.jai";
    #load "gl-renderer.jai";
    #load "immediate-geometry.jai";
    #load "gl-pixel-read.jai";
}

#scope_module
#import "Math";
#import "Hash_Table";
#import "freetype";
Basic :: #import "Basic";
Unicode :: #import "Unicode";

assert :: Basic.assert;

Image :: #import "stb_image";
Image_Write :: #import "stb_image_write";
Resize :: #import "stb_image_resize";

#if render_api == .OPENGL {
    GL :: #import "GL";
}

File :: #import "File";

Window_Type :: WT.Window_Type;

#if OS == .LINUX X :: #import "X11";
#if OS == .WINDOWS Win :: #import "internal/bindings/windows-api/types";

WT :: #import "Window_Type";

GLuint :: u32;
GLint :: s32;
