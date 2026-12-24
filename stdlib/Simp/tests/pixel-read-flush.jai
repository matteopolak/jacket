// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs OpenGL, which has no binding for Android, iOS or wasm") serial
// Ours: OpenGL may leave queued commands where they are until they are flushed, so asking whether a read is done has to
// flush them. A program that only asks would wait for ever otherwise. Most drivers flush by themselves, so this looks
// at what the driver is asked.
#import "Basic";
#import "Window_Creation";
#import "Simp";
GL :: #import "GL";

wait_sync: type_of(GL.gl.glClientWaitSync);
flushing: bool;

main :: () {
    window := create_window(64, 64, "pixel read flush");

    set_render_target(window, .LEFT_HANDED);
    target := texture_create_render_target(8, 8, .RGBA8);

    set_render_target(*target, .LEFT_HANDED);
    clear_render_target(1, 0, 0, 1);

    reader := pixel_read_begin(*target, .RGBA8);

    wait_sync = GL.gl.glClientWaitSync;

    GL.gl.glClientWaitSync = (sync: GL.GLsync, flags: GL.GLbitfield, timeout: GL.GLuint64) -> GL.GLenum #c_call {
        if flags & GL.GL_SYNC_FLUSH_COMMANDS_BIT flushing = true;

        return wait_sync(sync, flags, timeout);
    };

    pixel_read_is_done(reader);
    assert(flushing, "the read is polled without a flush");

    GL.gl.glClientWaitSync = wait_sync;
    bitmap := pixel_read_end(reader);

    assert(bitmap.data[0] == 255 && bitmap.data[1] == 0);
    print("ok\n");
}

//= stdout
//| ok
