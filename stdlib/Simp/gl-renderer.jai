// The shader that draws text.
// Sources: [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:22:00], [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:11:21], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 1:32:12]
shader_text: Shader;
// The shader that draws flat colors.
// Sources: [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:21:57], [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:11:21], [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid, 0:53:42]
shader_color: Shader;
// The shader that draws flat colors with blending.
// Sources: [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:22:00], [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:11:21]
shader_color_with_blend: Shader;
// The shader that draws sprites in a right-handed coordinate system.
// Sources: [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:22:00]
shader_sprite_right_handed: Shader;
// The shader that draws sprites in a left-handed coordinate system.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:11:21]
shader_sprite_left_handed: Shader;

// What Simp keeps for `window`, or null if it has not drawn into that window yet.
// Sources: [@focus-editor/focus, modules/Simp/backend/gl.jai:162], [@stvff/miv, main.jai:202], [@kevinw/jai-gpu, example/example_gl_backend.jai:92]
find_window_info :: (window: Window_Type) -> *Window_Info {
    for *info: prepared_windows if info.window == window return info;

    return null;
}

// Prepares `window` for drawing, remembering it on first use, and returns the sample count it got.
// Sources: [@irvingwash/pcompa, main.jai:300], [@carterhall/ender, main.jai:65], [@baileysostek/jaispritesheet, JaiSpritesheet/example/src/game.jai:29]
prepare_window :: (window: Window_Type, wanted_msaa: int) -> chosen_msaa: s32 {
    if Contexts.is_closed(window) return 0;

    for *info: prepared_windows if info.window == window {
        backend_init(info);
        return info.msaa;
    }

    info: Window_Info;
    info.window = window;
    info.wanted_msaa = cast(s32) wanted_msaa;
    backend_init(*info);
    if !prepared_windows.allocator.proc prepared_windows.allocator = context.default_allocator;

    Basic.array_add(*prepared_windows, info);

    return info.msaa;
}

// Prepares the OpenGL context of `info.window` and records its size, pixel scale and sample count in `info`.
//
// Does nothing if `info` was already initialised.
// Sources: [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:16:14], [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:11:03], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:11:24]
backend_init :: (info: *Window_Info) {
    if info.backend_initted_for_this_window return;

    Contexts.on_closing = retire_window_renderer;

    info.msaa = Contexts.prepare(info.window, info.wanted_msaa);

    #if OS == .LINUX {
        // The window is its own GLX drawable.
        info.specific.glx_window = info.window;
    } else #if OS == .WINDOWS {
        info.specific.hdc = cast(Win.HDC) Contexts.find(info.window).aux;
    }

    _, _, width, height, ok := Windows_API.get_dimensions(info.window, false);

    assert(ok, "native render window dimension query failed");
    info.window_width = width;
    info.window_height = height;
    info.pixel_scale = Scale.get_pixel_scale(info.window);
    info.backend_initted_for_this_window = true;
}

// Chooses where drawing goes, and what the coordinates mean. Anything drawn so far is flushed first.
//
// - window: the window to draw into from now on.
// - coords: `.RIGHT_HANDED` (the default) puts the origin at the bottom left with y growing up;
//   `.LEFT_HANDED` puts it at the top left with y growing down.
//
// ```jai,no_run,skip_on(wasm)
// #import "Window_Creation";
//
// window := create_window(800, 600, "simp");
// set_render_target(window, .LEFT_HANDED);
// ```
// Sources: [@jblow-stream-2022-02-11-dangerous-nights-crew-florida-edition, 1:58:45], [@konnortimmons1297/code_searcher, code_search.jai:541], [@irvingwash/pcompa, main.jai:310]
set_render_target :: (window: Window_Type, coords := Simp_Coordinate_System.RIGHT_HANDED) {
    immediate_flush();

    // What is drawn for a closed window goes nowhere, rather than into the window drawn before it.
    if Contexts.is_closed(window) {
        immediate_state.current_window_info = .{};
        immediate_state.texture_render_target = null;
        Contexts.select_none();
        return;
    }

    prepare_window(window, 4);
    if !Contexts.make_current(window) return;

    for info: prepared_windows if info.window == window {
        immediate_state.current_window_info = info;
        break;
    }

    immediate_state.coordinate_system = coords;
    immediate_state.texture_render_target = null;
    backend_set_render_target(*immediate_state.current_window_info);
    immediate_set_2d_projection(immediate_state.current_window_info.window_width, immediate_state.current_window_info.window_height);
}

// Draws into `texture` from now on. Anything drawn so far is flushed first.
//
// - texture: a texture made with `texture_create_render_target`.
// - coords: `.RIGHT_HANDED` (the default) puts the origin at the bottom left with y growing up;
//   `.LEFT_HANDED` puts it at the top left with y growing down.
//
// ```jai,no_run,skip_on(wasm)
// target := texture_create_render_target(256, 256, .RGBA8);
// set_render_target(*target);
// clear_render_target(0, 0, 0, 0);
// ```
// Sources: [@jblow-stream-2022-02-11-dangerous-nights-crew-florida-edition, 1:58:45], [@konnortimmons1297/code_searcher, code_search.jai:541], [@irvingwash/pcompa, main.jai:310]
set_render_target :: (texture: *Texture, coords := Simp_Coordinate_System.RIGHT_HANDED) {
    immediate_flush();
    assert(texture != null && (texture.flags & .Render_Target) != 0);
    immediate_state.coordinate_system = coords;
    immediate_state.texture_render_target = texture;
    backend_set_render_target(texture);
    immediate_set_2d_projection(texture.width, texture.height);
}

// Binds the window's default framebuffer and sets the viewport to its size.
// Sources: [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 3:30:22], [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:17:45], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:11:24]
backend_set_render_target :: (info: *Window_Info) {
    if !Contexts.make_current(info.window) return;
    require_gl_texture_context();
    GL.gl.glBindFramebuffer(GL.GL_FRAMEBUFFER, 0);
    GL.gl.glViewport(0, 0, cast(GL.GLsizei) (info.window_width * framebuffer_scale(info.pixel_scale) + 0.5), cast(GL.GLsizei) (info.window_height * framebuffer_scale(info.pixel_scale) + 0.5));
}

// Binds a framebuffer with `texture` attached, making one if this context has none for it, and sets the
// viewport to the texture's size.
// Sources: [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 3:30:22], [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:17:45], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:11:24]
backend_set_render_target :: (texture: *Texture) {
    require_gl_texture_context();
    key := Contexts.current_native();
    handle: u32;

    for entry: framebuffers if entry.selection.native == key && entry.texture == texture.gl_handle {
        handle = entry.framebuffer;
        break;
    }

    if handle == 0 {
        GL.gl.glGenFramebuffers(1, *handle);
        assert(handle != 0);
        if !framebuffers.allocator.proc framebuffers.allocator = context.default_allocator;
        Basic.array_add(*framebuffers, Framebuffer.{ Contexts.capture(), texture.gl_handle, handle });
    }

    GL.gl.glBindFramebuffer(GL.GL_FRAMEBUFFER, handle);
    attach_texture_framebuffer(GL.GL_FRAMEBUFFER, texture);
    assert(GL.gl.glCheckFramebufferStatus(GL.GL_FRAMEBUFFER) == GL.GL_FRAMEBUFFER_COMPLETE, "native texture framebuffer is incomplete");
    GL.gl.glViewport(0, 0, cast(GL.GLsizei) texture.width, cast(GL.GLsizei) texture.height);
}

// Tells Simp the window may have changed size or scale. Call it once per frame before drawing.
// Sources: [@konnortimmons1297/code_searcher, code_search.jai:561], [@irvingwash/pcompa, main.jai:213], [@arjenwitteveen/jai-midi, examples/keys.jai:89]
update_window :: (window: Window_Type) {
    if Contexts.is_closed(window) return;

    for *info: prepared_windows if info.window == window {
        _, _, width, height, ok := Windows_API.get_dimensions(window, false);

        assert(ok);
        info.pixel_scale = Scale.get_pixel_scale(window);
        Contexts.update(window);

        // A minimized window has no drawing area. Keep its last size: restoring it reports a resize.
        if width <= 0 || height <= 0 return;

        info.window_width = width;
        info.window_height = height;

        if immediate_state.texture_render_target == null && immediate_state.current_window_info.window == window {
            immediate_flush();
            immediate_state.current_window_info = info.*;
            backend_set_render_target(info);
            immediate_set_2d_projection(width, height);
        }

        return;
    }

    prepare_window(window, 4);
}

// The size of the window's drawing area in window units.
// Sources: [@jblow-stream-2023-07-12-treemap-viewer-part-3, 2:55:03], [@irvingwash/pcompa, main.jai:301], [@thegag96/raspberry-jai, src/main.jai:35]
get_render_dimensions :: (window: Window_Type) -> (width: s32, height: s32) {
    if Contexts.is_closed(window) return 0, 0;

    _, _, width, height, ok := Windows_API.get_dimensions(window, false);
    assert(ok, "native render dimension query failed");
    return width, height;
}

// Stops Simp from drawing to `window`. Calls that would draw to it do nothing until `enable_window`.
// Sources: [@irvingwash/pcompa, main.jai:231]
disable_window :: (window: Window_Type) {
    for item: disabled_windows if item == window return;
    if !disabled_windows.allocator.proc disabled_windows.allocator = context.default_allocator;
    Basic.array_add(*disabled_windows, window);
}

// Lets Simp draw to `window` again after `disable_window`.
// Sources: [@irvingwash/pcompa, main.jai:235]
enable_window :: (window: Window_Type) {
    for item, index: disabled_windows if item == window {
        Basic.array_unordered_remove_by_index(*disabled_windows, index);
        break;
    }
}

// Shows what was drawn to `window`. Anything still batched is drawn first.
//
// - vsync: waits for the display's next refresh before showing the frame. On by default.
//
// ```jai,no_run,skip_on(wasm)
// #import "Window_Creation";
//
// window := create_window(800, 600, "simp");
// set_render_target(window);
// clear_render_target(0, 0, 0, 1);
// swap_buffers(window);
// ```
// Sources: [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him-ezgdjvmyeh0, 0:04:42], [@konnortimmons1297/code_searcher, code_search.jai:814], [@irvingwash/pcompa, main.jai:171]
swap_buffers :: (window: Window_Type, vsync := true) {
    immediate_flush();
    for item: disabled_windows if item == window return;
    Contexts.swap(window, vsync);
}

// Sets the viewport to the window's current size.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 1:33:30], [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 0:39:19], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:11:24]
backend_resize_render_target :: (info: Window_Info) {
    GL.gl.glViewport(0, 0, cast(GL.GLsizei) (info.window_width * framebuffer_scale(info.pixel_scale) + 0.5), cast(GL.GLsizei) (info.window_height * framebuffer_scale(info.pixel_scale) + 0.5));
}

// Sends the queued OpenGL commands to the driver.
// Sources: [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 3:30:22], [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:17:45], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:11:27]
backend_flush :: () {
    GL.gl.glFlush();
}

// Adjusts a projection for the graphics API. OpenGL needs no change.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 1:33:30], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:11:30], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 1:08:03]
backend_tweak_projection_matrix :: (m: *Matrix4) {
    // Projection is already constructed in native OpenGL clip coordinates.
}

// Fills the current render target with one colour, and clears its depth and stencil.
//
// - r: red, from 0 to 1.
// - g: green, from 0 to 1.
// - b: blue, from 0 to 1.
// - a: alpha, from 0 to 1.
//
// ```jai,no_run,skip_on(wasm)
// clear_render_target(0.1, 0.1, 0.15, 1);
// ```
// Sources: [@konnortimmons1297/code_searcher, code_search.jai:587], [@irvingwash/pcompa, main.jai:59], [@arjenwitteveen/jai-midi, examples/keys.jai:140]
clear_render_target :: (r: float, g: float, b: float, a: float) {
    immediate_flush();
    require_gl_texture_context();
    GL.gl.glClearColor(r, g, b, a);
    GL.gl.glClear(GL.GL_COLOR_BUFFER_BIT | GL.GL_DEPTH_BUFFER_BIT | GL.GL_STENCIL_BUFFER_BIT);
}

// Limits drawing to a box, in the coordinates of the current render target.
//
// - p0: one corner of the box.
// - p1: the opposite corner. It must not be left of or below `p0`.
//
// ```jai,no_run,skip_on(wasm)
// set_scissor(.{ 10, 10 }, .{ 110, 60 });
// // ... draw: only this box shows ...
// clear_scissor();
// ```
// Sources: [@jblow-stream-2025-07-14-compiler-game-programming, 3:17:58], [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him, 4:37:25], [@awayofmusic/awayofmusic, thegame_renderer.jai:352]
set_scissor :: (p0: Vector2, p1: Vector2) {
    set_scissor(cast(s32) p0.x, cast(s32) p0.y, cast(s32) p1.x, cast(s32) p1.y);
}

// Limits drawing to a box, in the coordinates of the current render target.
//
// - x0: left edge.
// - y0: the edge with the smaller `y`.
// - x1: right edge. It must not be less than `x0`.
// - y1: the edge with the larger `y`. It must not be less than `y0`.
//
// ```jai,no_run,skip_on(wasm)
// set_scissor(10, 10, 110, 60);
// clear_scissor();
// ```
// Sources: [@jblow-stream-2025-07-14-compiler-game-programming, 3:17:58], [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him, 4:37:25], [@awayofmusic/awayofmusic, thegame_renderer.jai:352]
set_scissor :: (x0: s32, y0: s32, x1: s32, y1: s32) {
    immediate_flush();
    assert(x1 >= x0 && y1 >= y0);

    // Convert Cocoa points to device pixels. Win32/X11 window coordinates are already pixels.
    if !immediate_state.texture_render_target {
        scale := framebuffer_scale(immediate_state.current_window_info.pixel_scale);

        if scale != 1 {
            x0 = cast(s32) (x0 * scale + 0.5);
            x1 = cast(s32) (x1 * scale + 0.5);
            y0 = cast(s32) (y0 * scale + 0.5);
            y1 = cast(s32) (y1 * scale + 0.5);
        }
    }

    if immediate_state.coordinate_system == .LEFT_HANDED {
        height := cast(s32) (immediate_state.current_window_info.window_height * framebuffer_scale(immediate_state.current_window_info.pixel_scale) + 0.5);
        if immediate_state.texture_render_target height = immediate_state.texture_render_target.height;

        bottom := height - y1;

        y1 = height - y0;
        y0 = bottom;
    }

    GL.gl.glEnable(GL.GL_SCISSOR_TEST);
    GL.gl.glScissor(x0, y0, cast(GL.GLsizei) (x1 - x0), cast(GL.GLsizei) (y1 - y0));
}

// Lifts the limit set by `set_scissor`.
//
//
// ```jai,no_run,skip_on(wasm)
// set_scissor(0, 0, 100, 100);
// clear_scissor();
// ```
// Sources: [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him, 4:36:26], [@awayofmusic/awayofmusic, thegame_renderer.jai:441], [@samueldeboni/microui-jai, examples/example.jai:168]
clear_scissor :: () {
    immediate_flush();
    GL.gl.glDisable(GL.GL_SCISSOR_TEST);
}

// Throws away the corners waiting in the batch without drawing them.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 1:35:53], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:10:11], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 0:45:46]
immediate_reset :: () {
    immediate_state.num_vertices = 0;
}

// Starts a new batch. It does the same as `immediate_reset`.
// Sources: [@irvingwash/pcompa, main.jai:61], [@thegag96/raspberry-jai, src/main.jai:186], [@ivo-balbaert/the_way_to_jai, examples/33/33.15_drawing_texture.jai:66]
immediate_begin :: () {
    immediate_reset();
}

// Draws the batch now. Switching shader or texture, `swap_buffers` and a full batch do this on their own.
// Sources: [@jblow-2018-01-16-game-engine-programming-room-highlighting, 0:40:24], [@irvingwash/pcompa, main.jai:169], [@qiekn/enigmash, src/core/graphics.jai:27]
immediate_flush :: () {
    if immediate_state.num_vertices == 0 return;
    backend_draw_immediate_vertices(immediate_state.num_vertices);
    immediate_state.num_vertices = 0;
}

// Selects the shader for the next corners, drawing the batch first if the shader changes.
// Sources: [@yanchith/editor, src/renderer_simp.jai:212], [@dmoa/fishgame, source/main.jai:266], [@daafu/sokoban, src/game.jai:308]
immediate_set_shader :: (s: *Shader) {
    if immediate_state.current_shader == s return;
    immediate_flush();
    immediate_state.current_shader = s;
}

// Selects the texture for the next corners, drawing the batch first if the texture changes.
// Sources: [@dmoa/fishgame, source/main.jai:269], [@daafu/sokoban, src/game.jai:316]
immediate_set_texture :: (texture: *Texture) {
    if immediate_texture == texture return;
    immediate_flush();
    immediate_texture = texture;
}

// Adds one corner to the batch. Every three corners make a triangle, and the batch is drawn when it fills or when something forces a flush.
//
// - position: where the corner is. With the 2D projection `z` is not used.
// - color_scale: multiplied into the colour the shader finds: the whole colour for
//   `set_shader_for_color`, the texel for images.
// - uv: which point of the texture this corner takes, from 0 to 1.
// - normal: the direction the surface faces, for shaders that light it.
//
// ```jai,no_run,skip_on(wasm)
// set_shader_for_color();
// #import "Math";
//
// red := Vector4.{ 1, 0, 0, 1 };
// immediate_vertex(.{ 100, 100, 0 }, red);
// immediate_vertex(.{ 200, 100, 0 }, red);
// immediate_vertex(.{ 150, 200, 0 }, red); // a triangle
// ```
// Sources: [@clorl/graph.jai, draw.jai:99], [@hankik/hank_modules, simproc/module.jai:200]
immediate_vertex :: (position: Vector3, color_scale: Vector4, uv: Vector2 = .{}, normal: Vector3 = .{}) {
    if immediate_state.num_vertices == Immediate_State.MAX_VERTICES immediate_flush();

    vertex := *immediate_state.vertices[immediate_state.num_vertices];
    vertex.* = .{};
    vertex.position = position;
    vertex.color_scale = color_scale;
    vertex.uv0 = uv;
    vertex.normal = normal;
    immediate_state.num_vertices += 1;
}

// Sets the projection to map the drawing units of a render target of the given size onto the screen, for the
// current coordinate system.
//
// Does not send it to the shader; see [set_projection].
// Sources: [@jdiaz97/bombjai, src/gfx/render.jai:22], [@clibc/jaigameoflife, gameoflife.jai:157], [@karl-zylinski/learning-jai-by-making-a-game, main.jai:101]
immediate_set_2d_projection :: (render_target_width: s32, render_target_height: s32) {
    assert(render_target_width > 0 && render_target_height > 0);
    projection = .{};
    projection.floats[0] = 2.0 / cast(float) render_target_width;
    projection.floats[5] = 2.0 / cast(float) render_target_height;
    projection.floats[10] = -1;
    projection.floats[12] = -1;
    projection.floats[13] = -1;
    projection.floats[15] = 1;

    if immediate_state.coordinate_system == .LEFT_HANDED {
        projection.floats[5] = -projection.floats[5];
        projection.floats[13] = 1;
    }
}

// Sends the current projection to the current shader.
// Sources: [@yanchith/editor, src/renderer_simp.jai:213], [@dmoa/fishgame, source/main.jai:267], [@daafu/sokoban, src/game.jai:315]
set_projection :: () {
    assert(immediate_state.current_shader != null);
    set_parameter(immediate_state.current_shader, "transform", projection);
}

// Draws the following triangles in plain colours, with no texture.
//
// - enable_blend: mixes with what is already on screen using the alpha of the colour. Off by default,
//   which overwrites.
//
// ```jai,no_run,skip_on(wasm)
// set_shader_for_color(enable_blend = true);
// immediate_quad(10, 10, 110, 60, .{ 0, 0.5, 1, 0.5 });
// ```
// Sources: [@jblow-stream-2022-07-18-line-must-be-drawn-here, 1:34:42], [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him, 2:05:25], [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him-ezgdjvmyeh0, 1:15:01]
set_shader_for_color :: (enable_blend := false) {
    ensure_renderer();
    immediate_set_texture(null);
    if enable_blend immediate_set_shader(*shader_color_with_blend);
    else immediate_set_shader(*shader_color);
}

// Draws the following triangles with the text shader, which colours glyph coverage from the texture.
// Sources: [@awayofmusic/awayofmusic, thegame_renderer.jai:430], [@jdiaz97/bombjai, src/gfx/render.jai:307], [@yasinkaraaslan/6502-jai, examples/01_loading_a_binary/main.jai:140]
set_shader_for_text :: () {
    ensure_renderer();
    immediate_set_shader(*shader_text);
}

// Draws the following triangles with `texture`, scaled by their colours.
//
// - texture: the texture to draw.
//
// ```jai,no_run,skip_on(wasm)
// texture: Texture;
// texture_load_from_file(*texture, "sprite.png");
//
// set_shader_for_images(*texture);
// immediate_quad(.{ 10, 10 }, .{ 138, 10 }, .{ 138, 138 }, .{ 10, 138 });
// ```
// Sources: [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him, 3:05:50], [@irvingwash/pcompa, main.jai:66], [@qiekn/enigmash, src/core/graphics.jai:17]
set_shader_for_images :: (texture: *Texture) {
    ensure_renderer();
    immediate_set_texture(texture);
    if immediate_state.coordinate_system == .LEFT_HANDED immediate_set_shader(*shader_sprite_left_handed);
    else immediate_set_shader(*shader_sprite_right_handed);
}

// Binds `texture` to texture unit 0 and points the shader's `diffuse_texture` at it.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 1:35:39], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:11:24], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 1:08:03]
backend_set_texture :: (shader: *Shader, texture: *Texture) {
    GL.gl.glActiveTexture(GL.GL_TEXTURE0);
    GL.gl.glBindTexture(GL.GL_TEXTURE_2D, texture.gl_handle);
    GL.gl.glUniform1i(shader.diffuse_texture_loc, 0);
}

// Draws the first `num_vertices` queued corners as triangles with the current shader, which defaults to
// the colour shader.
// Sources: [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:11:47]
backend_draw_immediate_vertices :: (num_vertices: int) {
    ensure_renderer();
    if !immediate_state.current_shader immediate_state.current_shader = *shader_color;

    shader := immediate_state.current_shader;

    backend_use_shader(shader);
    set_projection();

    if shader.alpha_blend {
        GL.gl.glEnable(GL.GL_BLEND);
        GL.gl.glBlendFuncSeparate(GL.GL_SRC_ALPHA, GL.GL_ONE_MINUS_SRC_ALPHA, GL.GL_ONE, GL.GL_ONE_MINUS_SRC_ALPHA);
    } else GL.gl.glDisable(GL.GL_BLEND);

    GL.gl.glBindVertexArray(renderer_vao);
    GL.gl.glBindBuffer(GL.GL_ARRAY_BUFFER, renderer_vbo);
    GL.gl.glBufferData(GL.GL_ARRAY_BUFFER, cast(GL.GLsizeiptr) (num_vertices * size_of(Immediate_Vertex)), immediate_state.vertices.data, GL.GL_STREAM_DRAW);
    vertex_attribute(shader.position_loc, 3, offset_of(Immediate_Vertex.position));
    vertex_attribute(shader.color_scale_loc, 4, offset_of(Immediate_Vertex.color_scale));
    vertex_attribute(shader.normal_loc, 3, offset_of(Immediate_Vertex.normal));
    vertex_attribute(shader.tangent_loc, 4, offset_of(Immediate_Vertex.tangent));
    vertex_attribute(shader.uv_0_loc, 2, offset_of(Immediate_Vertex.uv0));
    vertex_attribute(shader.uv_1_loc, 2, offset_of(Immediate_Vertex.uv1));
    if immediate_texture backend_set_texture(shader, immediate_texture);

    GL.gl.glDrawArrays(GL.GL_TRIANGLES, 0, cast(GL.GLsizei) num_vertices);
}

// Draws `text` in one line and returns its width in pixels.
//
// - font: a font from `load_font`.
// - x: where the text starts, in the units of the render target.
// - y: the baseline of the text.
// - text: UTF-8.
// - color: white by default.
// - effects: `Font_Effects` flags.
//
// ```jai,no_run,skip_on(wasm)
// font := load_font("", "Roboto-Regular.ttf", 24);
// width := draw_text(font, 20, 40, "Score: 120", .{ 1, 1, 0, 1 });
// ```
// Sources: [@jblow-stream-2022-01-12-dangerous-nights-crew, 3:03:00], [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him-ikfxywdl5og, 1:04:24], [@jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long, 7:31:12]
draw_text :: (font: *Dynamic_Font, x: s64, y: s64, text: string, color := Vector4.{ 1, 1, 1, 1 }, effects: Font_Effects = 0) -> width: s64 {
    width := prepare_text(font, text, effects);
    draw_prepared_text(font, x, y, color, effects);
    return width;
}

// Draws the text last given to `prepare_text`, so a text drawn many times is laid out once.
//
// - font: the font the text was prepared with.
// - x: where the text starts.
// - y: the baseline of the text.
// - color: white by default.
// - effects: `Font_Effects` flags. The text is drawn with the glyphs the font makes for these effects, whatever it was prepared with.
//
// ```jai,no_run,skip_on(wasm)
// font := load_font("", "Roboto-Regular.ttf", 24);
// prepare_text(font, "Paused");
// draw_prepared_text(font, 20, 40);
// draw_prepared_text(font, 20, 80, .{ 1, 0.5, 0.5, 1 });
// ```
// Sources: [@jblow-stream-2022-07-07-bananas-resurrections, 0:50:46], [@jblow-stream-2022-01-12-dangerous-nights-crew, 3:01:32], [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him-ikfxywdl5og, 1:09:40]
draw_prepared_text :: (font: *Dynamic_Font, x: s64, y: s64, color := Vector4.{ 1, 1, 1, 1 }, effects: Font_Effects = 0) {
    baseline := y;
    if immediate_state.coordinate_system == .LEFT_HANDED baseline = -baseline;
    generate_quads_for_prepared_text(font, x, baseline, effects);
    draw_generated_quads(font, color);
}

// Draws the quads in `font.current_quads`, each tinted by `color` and its own colour.
//
// Uploads any glyph atlas page that changed first, and flushes when done.
// Sources: [@gmoshkin/log_viewer, main.jai:878], [@hfr4/jai_onefile_applications, Draw.jai:437], [@nick-celestin-zizic/joogle, codex_view/src/draw_live_allocations.jai:1171]
draw_generated_quads :: (font: *Dynamic_Font, color := Vector4.{ 1, 1, 1, 1 }) {
    set_shader_for_text();

    for quad: font.current_quads {
        page := quad.glyph.page;
        if page.dirty {
            immediate_flush();
            backend_update_texture(*page.texture, page.bitmap_data);
            page.dirty = false;
        }

        immediate_set_texture(*page.texture);
        p0 := quad.p0;
        p1 := quad.p1;
        p2 := quad.p2;
        p3 := quad.p3;

        if immediate_state.coordinate_system == .LEFT_HANDED {
            p0.y = -p0.y;
            p1.y = -p1.y;
            p2.y = -p2.y;
            p3.y = -p3.y;
        }

        immediate_quad(p0, p1, p2, p3, .{ color.x * quad.color.x, color.y * quad.color.y, color.z * quad.color.z, color.w * quad.color.w }, .{ quad.u0, quad.v1 }, .{ quad.u1, quad.v1 }, .{ quad.u1, quad.v0 }, .{ quad.u0, quad.v0 });
    }

    immediate_flush();
}

#scope_module
Windows_API :: #import "Window_Creation";
Scale :: #import "internal/window/pixel-scale";
Contexts :: #import "internal/rendering/window-contexts";

immediate_state: Immediate_State;
immediate_texture: *Texture;
projection: Matrix4;
renderer_vao, renderer_vbo: u32;
renderer_native: *void;

Renderer_Objects :: struct {
    native: *void;
    vao: u32;
    vbo: u32;
}

renderer_objects: [..] Renderer_Objects;

Framebuffer :: struct {
    selection: Contexts.Selection;
    texture: u32;
    framebuffer: u32;
}

framebuffers: [..] Framebuffer;
disabled_windows: [..] Window_Type;

depth_texture_format :: (format: Texture_Format) -> bool {
    return format == .D16 || format == .D24S8 || format == .D32F || format == .D32FS8;
}

stencil_texture_format :: (format: Texture_Format) -> bool {
    return format == .D24S8 || format == .D32FS8;
}

attach_texture_framebuffer :: (target: u32, texture: *Texture) {
    GL.gl.glFramebufferTexture2D(target, GL.GL_COLOR_ATTACHMENT0, GL.GL_TEXTURE_2D, 0, 0);
    GL.gl.glFramebufferTexture2D(target, GL.GL_DEPTH_STENCIL_ATTACHMENT, GL.GL_TEXTURE_2D, 0, 0);
    attachment: u32 = GL.GL_COLOR_ATTACHMENT0;
    buffer: u32 = GL.GL_COLOR_ATTACHMENT0;

    if depth_texture_format(texture.format) {
        attachment = GL.GL_DEPTH_ATTACHMENT;
        buffer = GL.GL_NONE;
        if stencil_texture_format(texture.format) attachment = GL.GL_DEPTH_STENCIL_ATTACHMENT;
    }

    GL.gl.glFramebufferTexture2D(target, attachment, GL.GL_TEXTURE_2D, texture.gl_handle, 0);
    if target != GL.GL_DRAW_FRAMEBUFFER GL.gl.glReadBuffer(buffer);
    if target != GL.GL_READ_FRAMEBUFFER GL.gl.glDrawBuffer(buffer);
}

retire_window_renderer :: (window: Window_Type, native: *void) {
    immediate_flush();
    Contexts.make_current(window);
    retire_window_pixel_readers(native);

    for entry, index: renderer_objects if entry.native == native {
        GL.gl.glDeleteVertexArrays(1, *entry.vao);
        GL.gl.glDeleteBuffers(1, *entry.vbo);
        Basic.array_unordered_remove_by_index(*renderer_objects, index);
        break;
    }

    index := framebuffers.count;
    while index > 0 {
        index -= 1;
        entry := framebuffers[index];
        if entry.selection.native != native continue;

        GL.gl.glDeleteFramebuffers(1, *entry.framebuffer);
        Basic.array_unordered_remove_by_index(*framebuffers, index);
    }

    for info, position: prepared_windows if info.window == window {
        Basic.array_unordered_remove_by_index(*prepared_windows, position);
        break;
    }

    for item, position: disabled_windows if item == window {
        Basic.array_unordered_remove_by_index(*disabled_windows, position);
        break;
    }

    if immediate_state.current_window_info.window == window {
        immediate_state.current_window_info = .{};
        immediate_state.texture_render_target = null;
    }

    if renderer_native == native {
        renderer_native = null;
        renderer_vao = 0;
        renderer_vbo = 0;
    }

}

flush_texture_use :: (texture: u32) {
    if texture == 0 return;
    if (immediate_texture && immediate_texture.gl_handle == texture) || (immediate_state.texture_render_target && immediate_state.texture_render_target.gl_handle == texture) immediate_flush();
}

release_texture_framebuffers :: (texture: u32) {
    flush_texture_use(texture);
    if immediate_state.texture_render_target && immediate_state.texture_render_target.gl_handle == texture immediate_state.texture_render_target = null;

    if immediate_texture && immediate_texture.gl_handle == texture {
        immediate_texture = null;
    }

    previous := Contexts.capture();
    index := framebuffers.count;

    while index > 0 {
        index -= 1;
        entry := framebuffers[index];
        if entry.texture != texture continue;

        Contexts.restore(entry.selection);
        GL.gl.glDeleteFramebuffers(1, *entry.framebuffer);
        Basic.array_unordered_remove_by_index(*framebuffers, index);
    }

    Contexts.restore(previous);
}

vertex_attribute :: (location: s32, components: s32, offset: int) {
    if location < 0 return;
    GL.gl.glEnableVertexAttribArray(cast(u32) location);
    GL.gl.glVertexAttribPointer(cast(u32) location, components, GL.GL_FLOAT, false, cast(GL.GLsizei) size_of(Immediate_Vertex), cast(*void) offset);
}

ensure_renderer :: () {
    require_gl_texture_context();
    native := Contexts.current_native();
    if renderer_native == native && renderer_vao != 0 && GL.gl.glIsVertexArray(renderer_vao) return;

    renderer_native = native;
    renderer_vao = 0;
    renderer_vbo = 0;

    for entry: renderer_objects if entry.native == native {
        renderer_vao = entry.vao;
        renderer_vbo = entry.vbo;
        break;
    }

    if renderer_vao == 0 {
        GL.gl.glGenVertexArrays(1, *renderer_vao);
        GL.gl.glGenBuffers(1, *renderer_vbo);
        if !renderer_objects.allocator.proc renderer_objects.allocator = context.default_allocator;
        Basic.array_add(*renderer_objects, Renderer_Objects.{ native, renderer_vao, renderer_vbo });
    }

    if shader_color.gl_handle != 0 && GL.gl.glIsProgram(shader_color.gl_handle) return;

    initialize_builtin_shader(*shader_color, false, false, false);
    initialize_builtin_shader(*shader_color_with_blend, true, false, false);
    initialize_builtin_shader(*shader_text, true, true, false);
    initialize_builtin_shader(*shader_sprite_right_handed, true, true, true);
    initialize_builtin_shader(*shader_sprite_left_handed, true, true, false);
}

initialize_builtin_shader :: (shader: *Shader, blend: bool, texture: bool, flip: bool) {
    builder: Basic.String_Builder;

    Basic.append(*builder, "OUT_IN vec4 vertex_color;\nOUT_IN vec2 texture_uv;\n#ifdef VERTEX_SHADER\nin vec3 position; in vec4 color_scale; in vec2 uv_0; uniform mat4 transform;\nvoid main(){gl_Position=transform*vec4(position,1);vertex_color=color_scale;texture_uv=uv_0;");
    if flip Basic.append(*builder, "texture_uv.y=1.0-texture_uv.y;");

    Basic.append(*builder, "}\n#else\nout vec4 result; uniform sampler2D diffuse_texture;\nvoid main(){result=vertex_color;");
    if texture Basic.append(*builder, "result*=texture(diffuse_texture,texture_uv);");

    Basic.append(*builder, "}\n#endif\n");
    source := Basic.builder_to_string(*builder);

    defer Basic.free(source);
    shader.gl_handle = get_shader_program(source);
    assert(shader.gl_handle != 0, "built-in shader compilation failed");
    shader.alpha_blend = blend;
    backend_update_shader_parameter_locations(shader);
}

#scope_module
// Cocoa dimensions are points. Win32 and X11 dimensions already describe pixels.
framebuffer_scale :: (desktop_scale: float) -> float {
    #if OS == .MACOS return desktop_scale;
    return 1;
}
