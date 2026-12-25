// Uploads `bitmap` to the graphics card as `texture`. Returns `false` when that fails.
//
// - texture: gets the pixels. Its old storage is replaced.
//
// ```jai,no_run,skip_on(wasm)
// bitmap: Bitmap;
// bitmap_alloc(*bitmap, 16, 16, .RGBA8);
// defer deinit(*bitmap);
//
// texture: Texture;
// assert(texture_load_from_bitmap(*texture, *bitmap));
// ```
// Sources: [@hfr4/jai_aseprite_file_loader, example/example.jai:182], [@yasinkaraaslan/6502-jai, examples/01_loading_a_binary/main.jai:112], [@james-oswald/jai-simp-and-embed, main1.jai:28]
texture_load_from_bitmap :: (texture: *Texture, bitmap: *Bitmap) -> bool {
    return upload_bitmap(texture, bitmap);
}

// Reads an image file and uploads it as `map`. Returns `false` when it cannot read or decode the file.
//
// - map: gets the pixels.
// - filename: an image file in a format `bitmap_load` reads.
// - srgb: says the pixels are sRGB-encoded, which is what most image files hold, so they are converted
//   to linear when sampled.
// - build_mipmaps: also makes the half-size levels, so the image looks smooth when drawn small.
//
// ```jai,no_run,skip_on(wasm)
// texture: Texture;
// if !texture_load_from_file(*texture, "sprite.png", srgb = true, build_mipmaps = true) return;
// ```
// Sources: [@jblow-stream-2022-01-12-dangerous-nights-crew, 2:58:49], [@irvingwash/pcompa, main.jai:176], [@thegag96/raspberry-jai, src/main.jai:45]
texture_load_from_file :: (map: *Texture, filename: string, srgb := false, build_mipmaps := false) -> bool {
    bitmap: Bitmap;
    if !bitmap_load(*bitmap, filename) return false;

    defer deinit(*bitmap);
    if srgb bitmap.flags |= .IS_SRGB;

    if build_mipmaps bitmap_build_mipmaps(*bitmap);

    return upload_bitmap(map, *bitmap);
}

// Like `texture_load_from_file`, for an image that is already in memory.
//
// - texture: gets the pixels.
// - memory: the bytes of an image file.
// - srgb: says the pixels are sRGB-encoded, which is what most image files hold, so they are converted
//   to linear when sampled.
// - build_mipmaps: also makes the half-size levels, so the image looks smooth when drawn small.
//
// ```jai,no_run,skip_on(wasm)
// #import "File";
//
// file := read_entire_file("sprite.png");
// texture: Texture;
// if !texture_load_from_memory(*texture, cast([] u8) file) return;
// ```
// Sources: [@qiekn/enigmash, src/core/textures.jai:6], [@jdiaz97/bombjai, src/gfx/sprites.jai:38], [@mohankumargupta/shortcuts, shortcuts.jai:93]
texture_load_from_memory :: (texture: *Texture, memory: [] u8, srgb := false, build_mipmaps := false) -> bool {
    bitmap: Bitmap;
    if !bitmap_load_from_memory(*bitmap, memory) return false;

    defer deinit(*bitmap);
    if srgb bitmap.flags |= .IS_SRGB;

    if build_mipmaps bitmap_build_mipmaps(*bitmap);

    return upload_bitmap(texture, *bitmap);
}

// Frees the texture's storage on the graphics card.
// Sources: [@jblow-stream-2025-07-14-compiler-game-programming, 2:59:00], [@qiekn/ootss-cmd, src/ui/console_images.jai:309], [@irvingwash/pcompa, main.jai:192]
texture_destroy :: (texture: *Texture) {
    if texture.gl_handle != 0 {
        require_gl_texture_context();
        release_texture_framebuffers(texture.gl_handle);
        GL.gl.glDeleteTextures(1, *texture.gl_handle);
    }

    texture.* = .{};
}

// Replaces the storage of `texture` with `bitmap`, keeping its OpenGL name and so its framebuffer attachments.
//
// Uploads the whole bitmap as a new texture instead when `texture` has no OpenGL name or either side
// has mipmaps.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 1:32:33], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:11:24], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 1:08:16]
backend_realloc_texture :: (texture: *Texture, bitmap: *Bitmap) {
    flush_texture_use(texture.gl_handle);

    if texture.gl_handle == 0 || texture.mipmap_count != 1 || bitmap.mipmap_count != 1 {
        upload_bitmap(texture, bitmap);
        return;
    }

    assert(texture.depth == 1 && texture.array_length == 1);
    assert((texture.flags & ~(.sRGB | .Render_Target | .No_Skip_Mipmaps)) == 0, "only ordinary 2D texture reallocation is implemented");
    flags := texture.flags & ~ .sRGB;
    if bitmap.flags & .IS_SRGB flags |= .sRGB;

    description, known := texture_gl_format(bitmap.format, (flags & .sRGB) != 0);

    assert(known && is_supported(bitmap.format), "unsupported texture reallocation format");
    assert((flags & .Render_Target) == 0 || !description.compressed, "compressed render targets are unsupported");
    packed, ok := pack_bitmap(bitmap);

    assert(ok, "invalid bitmap storage for texture reallocation");
    defer Basic.free(packed.data);
    previous := save_texture_state();

    defer restore_texture_state(previous);
    GL.gl.glBindTexture(GL.GL_TEXTURE_2D, texture.gl_handle);
    GL.gl.glPixelStorei(GL.GL_UNPACK_ALIGNMENT, 1);
    GL.gl.glPixelStorei(GL.GL_UNPACK_ROW_LENGTH, 0);
    prepare_client_unpack();

    if description.compressed {
        assert(GL.gl.glCompressedTexImage2D != null, "compressed texture entry point is unavailable");
        GL.gl.glCompressedTexImage2D(GL.GL_TEXTURE_2D, 0, description.internal, cast(GL.GLsizei) bitmap.width, cast(GL.GLsizei) bitmap.height, 0, cast(GL.GLsizei) packed.count, packed.data);
    } else {
        GL.gl.glTexImage2D(GL.GL_TEXTURE_2D, 0, cast(s32) description.internal, cast(GL.GLsizei) bitmap.width, cast(GL.GLsizei) bitmap.height, 0, description.external, description.scalar, packed.data);
    }

    filter := GL.GL_LINEAR;
    if description.integer || (flags & .Render_Target) != 0 filter = GL.GL_NEAREST;

    GL.gl.glTexParameteri(GL.GL_TEXTURE_2D, GL.GL_TEXTURE_MIN_FILTER, cast(s32) filter);
    GL.gl.glTexParameteri(GL.GL_TEXTURE_2D, GL.GL_TEXTURE_MAG_FILTER, cast(s32) filter);
    // Preserve the native name, including existing framebuffer attachments.
    texture.width = bitmap.width;
    texture.height = bitmap.height;
    texture.format = bitmap.format;
    texture.flags = flags;
    texture.mipmap_count = 1;
}

// Copies `bitmap` into `texture`, reallocating first when the size, format, mipmap count or colour space differ.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 1:33:27], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:11:27], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 1:08:16]
backend_update_texture :: (texture: *Texture, bitmap: *Bitmap) {
    flush_texture_use(texture.gl_handle);

    // Reallocation is required if the public dimensions or format changed.
    color_space_changed := ((texture.flags & .sRGB) != 0) != ((bitmap.flags & .IS_SRGB) != 0);
    if texture.gl_handle == 0 || texture.width != bitmap.width || texture.height != bitmap.height || texture.format != bitmap.format || texture.mipmap_count != bitmap.mipmap_count || color_space_changed {
        backend_realloc_texture(texture, bitmap);
        return;
    }

    description, known := texture_gl_format(bitmap.format, (texture.flags & .sRGB) != 0);

    assert(known, "unknown texture subimage format");
    views, valid := texture_mip_views(bitmap);

    assert(valid, "invalid bitmap mip storage for texture update");
    defer Basic.array_free(views);
    require_gl_texture_context();
    previous := save_texture_state();

    defer restore_texture_state(previous);
    GL.gl.glBindTexture(GL.GL_TEXTURE_2D, texture.gl_handle);
    GL.gl.glPixelStorei(GL.GL_UNPACK_ALIGNMENT, 1);
    GL.gl.glPixelStorei(GL.GL_UNPACK_ROW_LENGTH, 0);
    prepare_client_unpack();

    for view, level: views {
        packed, ok := pack_bitmap(*view);

        assert(ok, "invalid bitmap storage for texture update");
        defer Basic.free(packed.data);

        if description.compressed {
            assert(GL.gl.glCompressedTexSubImage2D != null, "compressed texture update entry point is unavailable");
            GL.gl.glCompressedTexSubImage2D(GL.GL_TEXTURE_2D, cast(s32) level, 0, 0, cast(GL.GLsizei) view.width, cast(GL.GLsizei) view.height, description.internal, cast(GL.GLsizei) packed.count, packed.data);
        } else {
            GL.gl.glTexSubImage2D(GL.GL_TEXTURE_2D, cast(s32) level, 0, 0, cast(GL.GLsizei) view.width, cast(GL.GLsizei) view.height, description.external, description.scalar, packed.data);
        }
    }

}

// Makes an empty texture that can be drawn into: make it current with `set_render_target`, then draw as usual.
//
// - width: in pixels.
// - height: in pixels.
// - format: how a pixel is stored, for instance `.RGBA8`.
// - flags: extra `Texture_Flags`, such as `.sRGB`. `.Render_Target` is always added.
//
// ```jai,no_run,skip_on(wasm)
// #import "Window_Creation";
//
// window := create_window(800, 600, "simp");
// target := texture_create_render_target(512, 512, .RGBA8);
// set_render_target(*target);
// // ... draw ...
// set_render_target(window);
// // now draw `target` like any texture
// ```
// Sources: [@spvky/room, src/render.jai:81], [@ksnnacar/enet-jai, examples/render_to_texture.jai:32], [@dgrisham/jai-simp, examples/render_to_texture.jai:32]
texture_create_render_target :: (width: s32, height: s32, format: Texture_Format, flags: Texture_Flags = 0) -> Texture {
    result: Texture;
    result.width = width;
    result.height = height;
    result.format = format;
    result.flags = flags | .Render_Target;
    backend_create_render_target(*result);

    return result;
}

// Makes the OpenGL storage for `texture`, which has its size and format set, and marks it a render target.
//
// On success a previous OpenGL name of `texture` is deleted; on failure, such as a size past what the card takes,
// `texture` is left unchanged and an error is logged.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 1:32:36], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:11:24], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 1:08:16]
backend_create_render_target :: (texture: *Texture) {
    assert(texture.width > 0 && texture.height > 0 && texture.depth == 1 && texture.array_length == 1 && texture.mipmap_count == 1);
    assert((texture.flags & ~(.sRGB | .Render_Target | .No_Skip_Mipmaps)) == 0, "only ordinary 2D render-target texture storage is implemented");
    description, known := texture_gl_format(texture.format, (texture.flags & .sRGB) != 0);

    assert(known && !description.compressed, "compressed or unknown render-target format");
    assert(is_supported(texture.format), "texture format is unsupported by the current OpenGL context");
    require_gl_texture_context();
    previous := save_texture_state();

    defer restore_texture_state(previous);
    handle: GLuint;

    GL.gl.glGenTextures(1, *handle);
    error := GL.gl.glGetError();
    if handle == 0 || error != GL.GL_NO_ERROR {
        report_render_target_failure(texture, error);
        return;
    }

    GL.gl.glBindTexture(GL.GL_TEXTURE_2D, handle);
    prepare_client_unpack();
    GL.gl.glTexImage2D(GL.GL_TEXTURE_2D, 0, cast(s32) description.internal, cast(GL.GLsizei) texture.width, cast(GL.GLsizei) texture.height, 0, description.external, description.scalar, null);
    GL.gl.glTexParameteri(GL.GL_TEXTURE_2D, GL.GL_TEXTURE_MIN_FILTER, GL.GL_NEAREST);
    GL.gl.glTexParameteri(GL.GL_TEXTURE_2D, GL.GL_TEXTURE_MAG_FILTER, GL.GL_NEAREST);
    GL.gl.glTexParameteri(GL.GL_TEXTURE_2D, GL.GL_TEXTURE_WRAP_S, GL.GL_CLAMP_TO_EDGE);
    GL.gl.glTexParameteri(GL.GL_TEXTURE_2D, GL.GL_TEXTURE_WRAP_T, GL.GL_CLAMP_TO_EDGE);
    error = GL.gl.glGetError();
    if error != GL.GL_NO_ERROR {
        GL.gl.glDeleteTextures(1, *handle);
        report_render_target_failure(texture, error);
        return;
    }

    if texture.gl_handle != 0 {
        old_handle := texture.gl_handle;
        release_texture_framebuffers(old_handle);
        GL.gl.glDeleteTextures(1, *old_handle);
        if cast,trunc(u32) previous.binding == old_handle previous.binding = cast,trunc(s32) handle;
    }

    texture.gl_handle = handle;
    texture.mipmap_count = 1;
    texture.flags |= .Render_Target;
}

// Whether the graphics card can use a texture of this format.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 1:41:34], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:11:27], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 1:08:16]
is_supported :: (tf: Texture_Format) -> bool {
    description, known := describe_gl_format(tf, false);
    if !known return false;
    if !has_gl_context() return false;

    require_gl_texture_context();
    major, minor := GL.gl_get_version();
    if major < 3 return false;

    if (major > 4 || (major == 4 && minor >= 3)) && GL.gl.glGetInternalformativ {
        supported: s32;
        GL.gl.glGetInternalformativ(GL.GL_TEXTURE_2D, description.internal, GL.GL_INTERNALFORMAT_SUPPORTED, 1, *supported);
        return supported != 0;
    }

    if tf == .BC1 || tf == .BC3 return GL.gl_supports_extension("GL_EXT_texture_compression_s3tc");
    if tf == .BC4 || tf == .BC5 return major >= 3 || GL.gl_supports_extension("GL_ARB_texture_compression_rgtc");
    if tf == .BC6 || tf == .BC7 return major > 4 || (major == 4 && minor >= 2) || GL.gl_supports_extension("GL_ARB_texture_compression_bptc");
    if tf == .B5G6R5 return major > 4 || (major == 4 && minor >= 1) || GL.gl_supports_extension("GL_ARB_ES2_compatibility");
    if tf >= .ETC_RGB && tf <= .ETC_RGB_A1 return major > 4 || (major == 4 && minor >= 3) || GL.gl_supports_extension("GL_ARB_ES3_compatibility");

    // Sized scalar/integer/depth formats in this backend require desktop GL 3.
    return major >= 3;
}

#scope_module
#load "../internal/rendering/texture-packing.jai";

GL_Texture_State :: struct {
    binding, alignment, row_length: s32;
    unpack_buffer, skip_rows, skip_pixels, swap_bytes: s32;
}

// Whether an OpenGL context is current. macOS crashes on a GL call made before there is one, so CGL is asked there;
// elsewhere GL is, which also counts a context that something other than the window system made.
has_gl_context :: () -> bool {
    #if OS == .MACOS return Contexts.current_native() != null;
    else return GL.gl.glGetString(GL.GL_VERSION) != null;
}

// Every draw, clear and texture call checks the context, so the procedure table is resolved
// only when the current context changes: resolving it looks up each GL entry point by name.
require_gl_texture_context :: () {
    assert(has_gl_context(), "a current desktop OpenGL context is required");
    native := Contexts.current_native();

    if native != loaded_gl_context {
        Generate :: #type (n: GL.GLsizei, textures: *GLuint) #c_call;
        Bind :: #type (target: GL.GLenum, texture: GLuint) #c_call;
        Delete :: #type (n: GL.GLsizei, textures: *GLuint) #c_call;
        Bind_Buffer :: #type (target: GL.GLenum, buffer: GLuint) #c_call;

        GL.gl_load(*GL.gl);
        generate: Generate = GL.gl.glGenTextures;
        bind: Bind = GL.gl.glBindTexture;
        release: Delete = GL.gl.glDeleteTextures;
        bind_buffer: Bind_Buffer = GL.gl.glBindBuffer;

        assert(generate != null && bind != null && release != null && bind_buffer != null, "OpenGL texture entry points are unavailable");
        loaded_gl_context = native;
    }

    // Errors raised by the host program are not ours; start each operation from a clean state.
    drain_gl_errors();
}

loaded_gl_context: *void;

drain_gl_errors :: () {
    for 1..64 if GL.gl.glGetError() == GL.GL_NO_ERROR break;
}

save_texture_state :: () -> GL_Texture_State {
    result: GL_Texture_State;

    GL.gl.glGetIntegerv(GL.GL_TEXTURE_BINDING_2D, *result.binding);
    GL.gl.glGetIntegerv(GL.GL_UNPACK_ALIGNMENT, *result.alignment);
    GL.gl.glGetIntegerv(GL.GL_UNPACK_ROW_LENGTH, *result.row_length);
    GL.gl.glGetIntegerv(GL.GL_PIXEL_UNPACK_BUFFER_BINDING, *result.unpack_buffer);
    GL.gl.glGetIntegerv(GL.GL_UNPACK_SKIP_ROWS, *result.skip_rows);
    GL.gl.glGetIntegerv(GL.GL_UNPACK_SKIP_PIXELS, *result.skip_pixels);
    GL.gl.glGetIntegerv(GL.GL_UNPACK_SWAP_BYTES, *result.swap_bytes);

    return result;
}

restore_texture_state :: (state: GL_Texture_State) {
    GL.gl.glPixelStorei(GL.GL_UNPACK_ALIGNMENT, state.alignment);
    GL.gl.glPixelStorei(GL.GL_UNPACK_ROW_LENGTH, state.row_length);
    GL.gl.glPixelStorei(GL.GL_UNPACK_SKIP_ROWS, state.skip_rows);
    GL.gl.glPixelStorei(GL.GL_UNPACK_SKIP_PIXELS, state.skip_pixels);
    GL.gl.glPixelStorei(GL.GL_UNPACK_SWAP_BYTES, state.swap_bytes);
    GL.gl.glBindBuffer(GL.GL_PIXEL_UNPACK_BUFFER, cast,trunc(u32) state.unpack_buffer);
    GL.gl.glBindTexture(GL.GL_TEXTURE_2D, cast,trunc(u32) state.binding);
}

upload_bitmap :: (texture: *Texture, bitmap: *Bitmap) -> bool {
    flags := texture.flags & ~ .sRGB;
    if bitmap.flags & .IS_SRGB flags |= .sRGB;
    if (flags & ~(.sRGB | .No_Skip_Mipmaps | .Render_Target)) != 0 return false;

    description, known := texture_gl_format(bitmap.format, (flags & .sRGB) != 0);
    if !known return false;
    if (flags & .Render_Target) != 0 && description.compressed return false;

    if !has_gl_context() {
        context.logger("Simp: no OpenGL context is current: call set_render_target before loading a texture\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
        return false;
    }

    if !is_supported(bitmap.format) return false;

    views, valid := texture_mip_views(bitmap);
    if !valid return false;

    defer Basic.array_free(views);
    previous := save_texture_state();
    handle: GLuint;
    committed := false;

    defer {
        if !committed && handle != 0 {
            GL.gl.glDeleteTextures(1, *handle);
        }

        restore_texture_state(previous);
    }

    GL.gl.glGenTextures(1, *handle);
    error := GL.gl.glGetError();
    if handle == 0 || error != GL.GL_NO_ERROR return false;

    GL.gl.glBindTexture(GL.GL_TEXTURE_2D, handle);
    GL.gl.glPixelStorei(GL.GL_UNPACK_ALIGNMENT, 1);
    GL.gl.glPixelStorei(GL.GL_UNPACK_ROW_LENGTH, 0);
    prepare_client_unpack();

    for view, level: views {
        packed, ok := pack_bitmap(*view);
        if !ok return false;

        defer Basic.free(packed.data);

        if description.compressed {
            if !GL.gl.glCompressedTexImage2D return false;
            GL.gl.glCompressedTexImage2D(GL.GL_TEXTURE_2D, cast(s32) level, description.internal, cast(GL.GLsizei) view.width, cast(GL.GLsizei) view.height, 0, cast(GL.GLsizei) packed.count, packed.data);
        } else {
            GL.gl.glTexImage2D(GL.GL_TEXTURE_2D, cast(s32) level, cast(s32) description.internal, cast(GL.GLsizei) view.width, cast(GL.GLsizei) view.height, 0, description.external, description.scalar, packed.data);
        }
    }

    filter := GL.GL_LINEAR;
    if description.integer filter = GL.GL_NEAREST;

    GL.gl.glTexParameteri(GL.GL_TEXTURE_2D, GL.GL_TEXTURE_MIN_FILTER, cast(s32) filter);
    GL.gl.glTexParameteri(GL.GL_TEXTURE_2D, GL.GL_TEXTURE_MAG_FILTER, cast(s32) filter);
    GL.gl.glTexParameteri(GL.GL_TEXTURE_2D, GL.GL_TEXTURE_WRAP_S, GL.GL_CLAMP_TO_EDGE);
    GL.gl.glTexParameteri(GL.GL_TEXTURE_2D, GL.GL_TEXTURE_WRAP_T, GL.GL_CLAMP_TO_EDGE);
    levels := cast(u16) views.count;

    GL.gl.glTexParameteri(GL.GL_TEXTURE_2D, GL.GL_TEXTURE_MAX_LEVEL, cast(s32) levels - 1);

    if levels > 1 {
        mip_filter := GL.GL_LINEAR_MIPMAP_LINEAR;
        if description.integer mip_filter = GL.GL_NEAREST_MIPMAP_NEAREST;
        GL.gl.glTexParameteri(GL.GL_TEXTURE_2D, GL.GL_TEXTURE_MIN_FILTER, cast(s32) mip_filter);
    }

    error = GL.gl.glGetError();
    if error != GL.GL_NO_ERROR return false;

    old_handle := texture.gl_handle;
    if old_handle != 0 {
        release_texture_framebuffers(old_handle);
        GL.gl.glDeleteTextures(1, *old_handle);
        if cast,trunc(u32) previous.binding == old_handle previous.binding = cast,trunc(s32) handle;
    }

    texture.* = .{};
    texture.gl_handle = handle;
    texture.width = bitmap.width;
    texture.height = bitmap.height;
    texture.format = bitmap.format;
    texture.flags = flags;
    texture.mipmap_count = levels;
    committed = true;

    return true;
}

prepare_client_unpack :: () {
    GL.gl.glBindBuffer(GL.GL_PIXEL_UNPACK_BUFFER, 0);
    GL.gl.glPixelStorei(GL.GL_UNPACK_SKIP_ROWS, 0);
    GL.gl.glPixelStorei(GL.GL_UNPACK_SKIP_PIXELS, 0);
    GL.gl.glPixelStorei(GL.GL_UNPACK_SWAP_BYTES, 0);
}

texture_mip_views :: (bitmap: *Bitmap) -> [..] Bitmap, bool {
    views: [..] Bitmap;
    if bitmap.width <= 0 || bitmap.height <= 0 || bitmap.mipmap_count <= 0 || !bitmap.data.data return views, false;

    width := bitmap.width;
    height := bitmap.height;
    offset: int;

    for level: 0..bitmap.mipmap_count - 1 {
        _, row_bytes := get_image_size(bitmap.format, width, height);
        stride := (row_bytes + 3) & ~cast(int) 3;

        if level == 0 stride = row_stride(bitmap);

        rows := cast(int) height;
        if get_image_bytes_per_texel(bitmap.format) == 0 rows = (rows + 3) / 4;

        required := (rows - 1) * stride + row_bytes;
        if stride < row_bytes || offset + required > bitmap.data.count {
            Basic.array_free(views);
            return ([..] Bitmap).{}, false;
        }

        view := bitmap.*;
        view.width = width;
        view.height = height;
        view.stride = cast(s32) stride;
        view.mipmap_count = 1;
        view.data = .{ required, bitmap.data.data + offset };
        Basic.array_add(*views, view);
        offset += stride * rows;

        if level + 1 < bitmap.mipmap_count && width == 1 && height == 1 {
            Basic.array_free(views);
            return ([..] Bitmap).{}, false;
        }

        width = Basic.max(cast(s32) 1, width / 2);
        height = Basic.max(cast(s32) 1, height / 2);
    }

    return views, true;
}

report_render_target_failure :: (texture: *Texture, error: u32) {
    context.logger(Basic.tprint("could not make a % x % render target (OpenGL error %)\n", texture.width, texture.height, error), context.logger_data, Log_Info.{ common_flags = .ERROR });
}

// `describe_gl_format`, with sRGB grayscale too. Core OpenGL has no one- or two-channel sRGB format, so such pixels
// go into an sRGB one of three channels, to red, or red and green, as they do when not sRGB.
texture_gl_format :: (tf: Texture_Format, srgb: bool) -> GL_Image_Format, bool {
    gray := srgb && (tf == .R8 || tf == .RG8);
    description, known := describe_gl_format(tf, srgb && !gray);

    if gray description.internal = GL.GL_SRGB8;

    return description, known;
}
