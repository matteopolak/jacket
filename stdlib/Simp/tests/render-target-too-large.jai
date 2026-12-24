// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs OpenGL, which has no binding for Android, iOS or wasm") serial
// Ours: a render target larger than the graphics card takes has no OpenGL name, and the failure is logged
#import "Basic";
#import "Window_Creation";
#import "Simp";

errors: int;

count_errors :: (message: string, data: *void, info: Log_Info) {
    if info.common_flags & .ERROR errors += 1;
}

main :: () {
    window := create_window(100, 100, "render target size");

    set_render_target(window);

    new_context := context;
    new_context.logger = count_errors;

    push_context new_context {
        target := texture_create_render_target(100000, 100000, .RGBA8);
        assert(!target.gl_handle);
    }

    assert(errors == 1, "% errors logged", errors);
    print("ok\n");
}

//= stdout
//| ok
//= exit 0
