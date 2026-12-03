// Pixel formats, CPU-side bitmaps and GPU textures.

// The memory layout of one pixel. The uncompressed colour formats come first, then the float and
// integer formats, then block-compressed formats, then depth formats.
Texture_Format :: enum u16 {
    Unknown :: 0;

    R8 :: 1;
    RG8 :: 2;
    RGB8 :: 3;
    RGBA8 :: 4;
    RGBX8;
    BGRA8;
    B5G6R5;
    RGB10A2;
    R16;

    R16F :: 0x10;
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

    BC1 :: 0x100;
    BC3;
    BC4;
    BC5;
    BC6;
    BC7;

    ETC_RGB;
    ETC_RGBA;
    ETC_R;
    ETC_RG;
    ETC_RGB_A1;

    D16;
    D24S8;
    D32F;
    D32FS8;
}

// A pixel buffer in main memory. `data` holds `height` rows of `stride` bytes; with mipmaps the
// levels follow one another.
Bitmap :: struct {
    width: s32;
    height: s32;

    mipmap_count: s32 = 1;

    data: [] u8;
    stride: s32;

    flags: enum_flags u32 {
        FREE_DATA_ON_DEINIT :: 0x1;
        IS_SRGB :: 0x2;
    }

    format := Texture_Format.BGRA8;
}

Texture_Flags :: enum_flags u16 {
    sRGB;
    Cube;
    Array;
    Volume;
    Buffer;
    Render_Target;
    Multisampled;
    No_Skip_Mipmaps;
    Display_Target;
}

// How a texture is sampled when drawn at a different size.
Texture_Filter :: enum u8 {
    NEAREST;
    LINEAR;
}

// An image owned by the graphics API. The API's handle is in the platform-specific part.
Texture :: struct {
    width, height, depth: s32 = 1;
    mipmap_count: u16 = 1;
    array_length: u16 = 1;

    format: Texture_Format;
    flags: Texture_Flags;

    using specific: Texture_Platform_Specific;
}
