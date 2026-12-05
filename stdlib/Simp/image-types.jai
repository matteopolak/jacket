// How the texels of a bitmap or texture are laid out. `D...` formats hold depth (and stencil), `BC...` and `ETC_...`
// are block-compressed in 4 by 4 blocks.
// Sources: [@thegag96/raspberry-jai, src/main.jai:99], [@hfr4/jai_aseprite_file_loader, example/example.jai:129], [@baileysostek/jaispritesheet, JaiSpritesheet/module.jai:17]
Texture_Format :: enum u32 {
    Unknown;
    R8;
    RG8;
    RGB8;
    RGBA8;
    // Four bytes per texel; the fourth is ignored.
    RGBX8;
    BGRA8;
    B5G6R5;
    RGB10A2;
    R16;
    R16F;
    RG16F;
    RGBA16F;
    R32F;
    RG32F;
    RGBA32F;
    RG11B10F;
    RGB9E5F;
    R16I;
    RG16I;
    RGBA16I;
    R32I;
    RG32I;
    RGBA32I;
    D16;
    D24S8;
    D32F;
    D32FS8;
    BC1;
    BC3;
    BC4;
    BC5;
    BC6;
    BC7;
    ETC_R;
    ETC_RG;
    ETC_RGB;
    ETC_RGBA;
    ETC_RGB_A1;
}

#scope_module
// Properties of a [Bitmap].
Bitmap_Flags :: enum_flags u32 {
    // The bitmap owns `data`; `deinit` frees it.
    FREE_DATA_ON_DEINIT;
    // The color channels are sRGB-encoded.
    IS_SRGB;
}
#scope_export

// A decoded image in CPU memory. `data` holds `mipmap_count` levels, each half the size of the last, after the
// first level; rows of the first level are `stride` bytes apart.
// Sources: [@thegag96/raspberry-jai, src/main.jai:105], [@hfr4/jai_aseprite_file_loader, example/example.jai:127], [@baileysostek/jaispritesheet, JaiSpritesheet/module.jai:15]
Bitmap :: struct {
    data: [] u8;
    width: s32;
    height: s32;
    stride: s32;
    format := Texture_Format.RGBA8;
    mipmap_count: s32 = 1;
    flags: Bitmap_Flags;
}

// How a texture is sampled when it is drawn at another size.
Texture_Filter :: enum u32 {
    NEAREST;
    LINEAR;
}

// Properties of a [Texture]. Several are named as the callers spell them.
// Sources: [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 0:38:05], [@jblow-stream-2022-01-12-dangerous-nights-crew, 2:20:37], [@jblow-stream-2021-05-04-editing-text-files-3, 2:50:50]
Texture_Flags :: enum_flags u32 {
    // The color is sRGB-encoded and converted to linear when sampled.
    sRGB;
    // The texture can be drawn into.
    Render_Target;
    // Keeps the smallest mipmap levels when a render target is resized.
    No_Skip_Mipmaps;
}

// An image on the graphics card.
// Sources: [@hn-2022-05-04-bunnymark-gl-jai-200k-sprites-200fps-31257944], [@irvingwash/pcompa, main.jai:43], [@qiekn/enigmash, src/core/graphics.jai:9]
Texture :: struct {
    width: s32 = 1;
    height: s32 = 1;
    depth: s32 = 1;
    array_length: s32 = 1;
    mipmap_count: s32 = 1;
    // The graphics API's own handle; `gl_handle` for OpenGL.
    using platform: Texture_Platform_Specific;
    format: Texture_Format;
    flags: Texture_Flags;
}

// The part of a [Texture] that belongs to the graphics API. Empty when `render_api` is `.NONE`.
// Sources: [@jdiaz97/bombjai, src/gfx/sprites.jai:40]
Texture_Platform_Specific :: struct {
    #if render_api == .OPENGL {
        gl_handle: u32;
    }
}
