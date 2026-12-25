// test: skip_on(.ANDROID, .IOS, .WASM, reason = "Window_Creation makes no windows on Android, iOS or wasm") serial
// Ours: a texture loaded before any render target is set fails, and the log says what to call
#import "Basic";
#import "Window_Creation";
#import "Simp";

message: string;

keep_error :: (text: string, data: *void, info: Log_Info) {
    if info.common_flags & .ERROR message = copy_string(text);
}

main :: () {
    window := create_window(100, 100, "texture before render target");
    bitmap: Bitmap;

    bitmap_alloc(*bitmap, 2, 2, .RGBA8);
    defer deinit(*bitmap);
    texture: Texture;

    new_context := context;
    new_context.logger = keep_error;

    push_context new_context {
        assert(!is_supported(.RGBA8)); // asking is safe then too
        assert(!texture_load_from_bitmap(*texture, *bitmap));
    }

    print("%", message);
    set_render_target(window);
    assert(texture_load_from_bitmap(*texture, *bitmap));
    print("ok\n");
}

//= stdout
//| Simp: no OpenGL context is current: call set_render_target before loading a texture
//| ok
//= exit 0
